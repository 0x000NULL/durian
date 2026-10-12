//! A zip reader over CORE-ABI `FbFile` callbacks (docs/ffi-v1.4.md): the central directory
//! (names, CRC32s, sizes) without touching a member, and a member inflated through a small
//! window straight into a buffer of its own size. Stored and deflate only (`miniz_oxide`); no
//! zip64, no encryption. Every read goes through the app's callback, on the calling thread.

use miniz_oxide::inflate::TINFLStatus;
use miniz_oxide::inflate::core::{DecompressorOxide, decompress, inflate_flags};

/// The app's read callback, as v1.3's `FbFile` declares it.
pub type ReadFn = unsafe extern "C" fn(*mut std::ffi::c_void, u64, *mut u8, usize) -> i64;

/// One file during a call: its size and the app's callback. Nothing outlives the call.
#[derive(Clone, Copy)]
pub struct Source {
    pub size: u64,
    pub ctx: *mut std::ffi::c_void,
    pub read: ReadFn,
}

impl Source {
    /// Reads exactly `buf.len()` bytes at `offset`; a short or failed read is an error.
    pub fn read_at(&self, offset: u64, buf: &mut [u8]) -> Option<()> {
        let mut done = 0;
        while done < buf.len() {
            let n = unsafe { (self.read)(self.ctx, offset + done as u64, buf[done..].as_mut_ptr(), buf.len() - done) };
            if n <= 0 {
                return None;
            }
            done += (n as usize).min(buf.len() - done);
        }
        Some(())
    }

    pub fn starts_with(&self, magic: &[u8]) -> bool {
        let mut b = vec![0u8; magic.len()];
        self.size >= magic.len() as u64 && self.read_at(0, &mut b).is_some() && b == magic
    }

    /// A zip, by its first local header or an empty archive's end record.
    pub fn is_zip(&self) -> bool {
        self.starts_with(b"PK\x03\x04") || self.starts_with(b"PK\x05\x06")
    }
}

/// A member, from the central directory.
#[derive(Clone, Debug)]
pub struct Member {
    /// Its name without directories.
    pub name: String,
    pub crc: u32,
    pub packed: u64,
    pub size: u64,
    method: u16,
    local: u64,
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// The central directory: every file member (directories left out). `None` for a file that is
/// not a readable zip.
pub fn central(src: &Source) -> Option<Vec<Member>> {
    // the end record: the last 22 bytes when the zip has no comment (nearly always), else
    // somewhere in the last 22 + 65535; only then is the wider tail read
    if src.size < 22 {
        return None;
    }
    let find = |tail_len: usize| -> Option<(Vec<u8>, usize)> {
        let mut tail = vec![0u8; tail_len];
        src.read_at(src.size - tail_len as u64, &mut tail)?;
        let end = (0..=tail_len - 22).rev().find(|&i| u32_at(&tail, i) == 0x0605_4b50)?;
        Some((tail, end))
    };
    let (tail, end) = find(22).or_else(|| find(src.size.min(22 + 0xFFFF) as usize))?;
    let count = u16_at(&tail, end + 10) as usize;
    let dir_len = u32_at(&tail, end + 12) as u64;
    let dir_at = u32_at(&tail, end + 16) as u64;
    if count == 0xFFFF || dir_len == 0xFFFF_FFFF || dir_at == 0xFFFF_FFFF || dir_at + dir_len > src.size || dir_len > 16 << 20 {
        return None; // zip64 or damaged
    }
    let mut dir = vec![0u8; dir_len as usize];
    src.read_at(dir_at, &mut dir)?;
    let mut out = Vec::with_capacity(count);
    let mut at = 0;
    for _ in 0..count {
        if at + 46 > dir.len() || u32_at(&dir, at) != 0x0201_4b50 {
            return None;
        }
        let flags = u16_at(&dir, at + 8);
        let method = u16_at(&dir, at + 10);
        let (n, x, c) = (u16_at(&dir, at + 28) as usize, u16_at(&dir, at + 30) as usize, u16_at(&dir, at + 32) as usize);
        let raw = dir.get(at + 46..at + 46 + n)?;
        let full = String::from_utf8_lossy(raw);
        if flags & 1 != 0 {
            return None; // encrypted
        }
        if !full.ends_with('/') {
            out.push(Member {
                name: full.rsplit(['/', '\\']).next().unwrap_or(&full).to_string(),
                crc: u32_at(&dir, at + 16),
                packed: u32_at(&dir, at + 20) as u64,
                size: u32_at(&dir, at + 24) as u64,
                method,
                local: u32_at(&dir, at + 42) as u64,
            });
        }
        at += 46 + n + x + c;
    }
    Some(out)
}

/// The CRC32 (IEEE) of `b`.
pub fn crc32(b: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut t = [0u32; 256];
        let mut i = 0;
        while i < 256 {
            let mut c = i as u32;
            let mut k = 0;
            while k < 8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
                k += 1;
            }
            t[i] = c;
            i += 1;
        }
        t
    };
    !b.iter().fold(!0u32, |c, &x| TABLE[((c ^ x as u32) & 0xFF) as usize] ^ (c >> 8))
}

/// How much compressed data one read takes.
const WINDOW: usize = 64 << 10;

/// A member's bytes, inflated into a buffer of its size, its CRC checked. `None` for a damaged
/// member, a read error or an unsupported method.
pub fn read(src: &Source, m: &Member) -> Option<Vec<u8>> {
    let mut head = [0u8; 30];
    src.read_at(m.local, &mut head)?;
    if u32_at(&head, 0) != 0x0403_4b50 {
        return None;
    }
    let data_at = m.local + 30 + u16_at(&head, 26) as u64 + u16_at(&head, 28) as u64;
    if data_at + m.packed > src.size {
        return None;
    }
    let mut out = vec![0u8; usize::try_from(m.size).ok()?];
    match m.method {
        0 => {
            if m.packed != m.size {
                return None;
            }
            src.read_at(data_at, &mut out)?;
        }
        8 => {
            let mut d = Box::<DecompressorOxide>::default();
            let mut window = vec![0u8; WINDOW.min(m.packed as usize).max(1)];
            let (mut fed, mut start, mut end, mut out_pos) = (0u64, 0usize, 0usize, 0usize);
            loop {
                if start == end && fed < m.packed {
                    let n = window.len().min((m.packed - fed) as usize);
                    src.read_at(data_at + fed, &mut window[..n])?;
                    fed += n as u64;
                    (start, end) = (0, n);
                }
                let more = if fed < m.packed { inflate_flags::TINFL_FLAG_HAS_MORE_INPUT } else { 0 };
                let flags = inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF | more;
                let (status, used, wrote) = decompress(&mut d, &window[start..end], &mut out, out_pos, flags);
                start += used;
                out_pos += wrote;
                match status {
                    TINFLStatus::Done => break,
                    TINFLStatus::NeedsMoreInput if fed < m.packed || start < end => {}
                    _ => return None,
                }
            }
            if out_pos != out.len() {
                return None;
            }
        }
        _ => return None,
    }
    (crc32(&out) == m.crc).then_some(out)
}
