//! Durian's test harness library: opening carts (`.neo`, zip sets, folders of chips), running,
//! hashing and dumping the picture, input scripts. Used by the headless runner, the
//! `durian-test` CLI and the integration tests.

pub mod cpm;
pub mod test_sets;

use durian_core::cart::set::{SetDb, assemble_generic, is_bios_set};
use durian_core::cart::{Cart, CartError, neo};
use durian_core::{NeoGeo, SCREEN_H, SCREEN_W};
use std::io::Read;
use std::path::{Path, PathBuf};

/// A directory from env var `var`, relative paths taken from the workspace root. `None` when
/// unset (tests skip), unless `DURIAN_TESTS_REQUIRED=1`, which makes a missing test directory
/// a failure (CI sets it). `DURIAN_ROMS` (commercial games) is never required.
fn env_dir(var: &str, required: bool) -> Option<PathBuf> {
    match std::env::var_os(var) {
        Some(d) => {
            let p = PathBuf::from(d);
            Some(if p.is_relative() { Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(p) } else { p })
        }
        None => {
            if required && std::env::var("DURIAN_TESTS_REQUIRED").as_deref() == Ok("1") {
                panic!("{var} is unset and DURIAN_TESTS_REQUIRED=1");
            }
            None
        }
    }
}

/// `DURIAN_TESTS_REQUIRED=1`: a missing test directory or file fails instead of skipping.
pub fn tests_required() -> bool {
    std::env::var("DURIAN_TESTS_REQUIRED").as_deref() == Ok("1")
}

/// The downloaded test-program directory (`DURIAN_TESTS_DIR`, `scripts/fetch-tests.ps1`).
pub fn tests_dir() -> Option<PathBuf> {
    env_dir("DURIAN_TESTS_DIR", true)
}

/// The commercial game directory (`DURIAN_ROMS`). Read only: never write files beside the sets.
pub fn roms_dir() -> Option<PathBuf> {
    env_dir("DURIAN_ROMS", false)
}

/// The workspace root.
pub fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// One zip member, inflated.
struct Member {
    name: String,
    crc: u32,
    data: Vec<u8>,
}

fn read_zip(path: &Path) -> anyhow::Result<Vec<Member>> {
    let file = std::fs::File::open(path).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
    let mut z = zip::ZipArchive::new(std::io::BufReader::new(file)).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
    let mut out = Vec::with_capacity(z.len());
    for i in 0..z.len() {
        let mut f = z.by_index(i)?;
        if f.is_dir() {
            continue;
        }
        let full = f.name()?.into_owned();
        let name = full.rsplit('/').next().unwrap_or(&full).to_string();
        let crc = f.crc32();
        let mut data = Vec::with_capacity(f.size() as usize);
        f.read_to_end(&mut data)?;
        out.push(Member { name, crc, data });
    }
    Ok(out)
}

/// The zip's member names and CRCs, without inflating anything.
fn zip_index(path: &Path) -> anyhow::Result<Vec<(String, u32)>> {
    let file = std::fs::File::open(path)?;
    let mut z = zip::ZipArchive::new(std::io::BufReader::new(file))?;
    let mut out = Vec::new();
    for i in 0..z.len() {
        let f = z.by_index_raw(i)?;
        if !f.is_dir() {
            let full = f.name()?;
            out.push((full.rsplit('/').next().unwrap_or(&full).to_string(), f.crc32()));
        }
    }
    Ok(out)
}

fn stem(path: &Path) -> String {
    path.file_stem().unwrap_or_default().to_string_lossy().to_string()
}

/// The zip beside `path` holding every CRC in `missing`: the parent's own name first
/// (`<parent>.zip`), then every other zip in the folder (central directories only), so a
/// renamed parent is found as in CORE-ABI v1.4's `create_files`.
fn find_parent(path: &Path, parent: &str, missing: &[u32]) -> Option<PathBuf> {
    let holds = |p: &Path| zip_index(p).is_ok_and(|ix| missing.iter().all(|c| ix.iter().any(|m| m.1 == *c)));
    let named = path.with_file_name(format!("{parent}.zip"));
    if named.is_file() && holds(&named) {
        return Some(named);
    }
    let dir = path.parent()?;
    let mut zips: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p != path && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("zip")))
        .collect();
    zips.sort();
    zips.into_iter().find(|p| holds(p))
}

/// Opens a zip set: refuses BIOS sets, identifies the set by its members' CRCs (the name only
/// breaks ties), finds a clone's parent by CRC among the zips beside it, and assembles it; an
/// unknown zip falls back to chip names.
pub fn open_zip(path: &Path) -> anyhow::Result<Cart> {
    let name = stem(path);
    let index = zip_index(path)?;
    let names: Vec<(&str, u32)> = index.iter().map(|(n, c)| (n.as_str(), *c)).collect();
    if is_bios_set(&name, &names) {
        return Err(CartError::Bios(name).into());
    }
    let db = SetDb::get();
    let crcs: Vec<u32> = index.iter().map(|m| m.1).collect();
    let Some(set) = db.best(&name, &crcs) else {
        let files = read_zip(path)?.into_iter().map(|m| (m.name, m.data)).collect();
        return Ok(assemble_generic(&name, files)?);
    };
    // a clone's missing chips live in its parent's zip, beside it
    let missing = db.missing(set, &crcs);
    let parent_zip = match (&set.parent, missing.is_empty()) {
        (_, true) => None,
        (Some(p), false) => Some(
            find_parent(path, p, &missing)
                .ok_or_else(|| anyhow::anyhow!("{} is a clone of {p}: put {p}.zip (its parent set) in the same folder", set.name))?,
        ),
        (None, false) => None, // assemble names the missing chip
    };
    let mut members = read_zip(path)?;
    if let Some(pz) = &parent_zip {
        members.extend(read_zip(pz)?);
    }
    let mut fetch = |r: &durian_core::cart::set::RomSpec| -> Option<Vec<u8>> {
        let i = members
            .iter()
            .position(|m| r.crc.is_some_and(|c| c == m.crc))
            .or_else(|| members.iter().position(|m| r.name.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(&m.name))))?;
        Some(members[i].data.clone())
    };
    Ok(db.assemble(set, &mut fetch)?)
}

/// Opens a cart: `.neo`, a zip set, or a folder of loose chip files (generic names).
pub fn open_cart(path: &Path) -> anyhow::Result<Cart> {
    if path.is_dir() {
        let mut files = Vec::new();
        for e in std::fs::read_dir(path)? {
            let e = e?;
            if e.file_type()?.is_file() {
                files.push((e.file_name().to_string_lossy().to_string(), std::fs::read(e.path())?));
            }
        }
        return Ok(assemble_generic(&stem(path), files)?);
    }
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "zip" => open_zip(path),
        _ => {
            let data = std::fs::read(path).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
            if neo::is_neo(&data) {
                Ok(neo::parse(&data, &stem(path))?.0)
            } else {
                anyhow::bail!("{}: not a .neo file or a zip set", path.display())
            }
        }
    }
}

/// Opens a cart and powers the machine on.
pub fn open(path: &Path) -> anyhow::Result<NeoGeo> {
    Ok(NeoGeo::new(open_cart(path)?))
}

/// Opens and runs `frames` frames.
pub fn run(path: &Path, frames: u32) -> anyhow::Result<NeoGeo> {
    let mut ng = open(path)?;
    for _ in 0..frames {
        ng.run_frame();
    }
    Ok(ng)
}

/// The picture: width, height, RGBA8. The whole 320 x 224 frame (hashes and PNGs include the
/// 8 columns each side that cabinets hide).
pub fn picture(ng: &NeoGeo) -> (u32, u32, Vec<u8>) {
    let mut px = Vec::with_capacity(SCREEN_W * SCREEN_H * 4);
    for &c in &ng.frame {
        px.extend_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8, 0xFF]);
    }
    (SCREEN_W as u32, SCREEN_H as u32, px)
}

/// xxh3-64 of the picture (width and height as u32 LE, then RGBA8 rows), the golden hash.
pub fn frame_hash(ng: &NeoGeo) -> u64 {
    let (w, h, px) = picture(ng);
    let mut bytes = Vec::with_capacity(8 + px.len());
    bytes.extend_from_slice(&w.to_le_bytes());
    bytes.extend_from_slice(&h.to_le_bytes());
    bytes.extend_from_slice(&px);
    xxhash_rust::xxh3::xxh3_64(&bytes)
}

/// Writes the picture as an RGB PNG at its native size.
pub fn write_png(ng: &NeoGeo, path: &Path) -> anyhow::Result<()> {
    let (w, h, px) = picture(ng);
    let rgb: Vec<u8> = px.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
    let file = std::io::BufWriter::new(std::fs::File::create(path).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?);
    let mut enc = png::Encoder::new(file, w, h);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()?.write_image_data(&rgb)?;
    Ok(())
}

/// Writes 44.1 kHz 16-bit stereo frames (`NeoGeo::drain_audio`) as a WAV file.
pub fn write_wav(frames: &[i16], path: &Path) -> anyhow::Result<()> {
    let data = (frames.len() * 2) as u32;
    let mut w = Vec::with_capacity(44 + data as usize);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + data).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes()); // PCM
    w.extend_from_slice(&2u16.to_le_bytes()); // stereo
    w.extend_from_slice(&44_100u32.to_le_bytes());
    w.extend_from_slice(&(44_100u32 * 4).to_le_bytes());
    w.extend_from_slice(&4u16.to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&data.to_le_bytes());
    for s in frames {
        w.extend_from_slice(&s.to_le_bytes());
    }
    std::fs::write(path, w)?;
    Ok(())
}

/// One line on what was loaded.
pub fn boot_line(ng: &NeoGeo) -> String {
    let c = &ng.board.cart;
    let ngh = c.header().map(|h| format!("NGH {:04X}", h.ngh)).unwrap_or_else(|| "no header".into());
    format!("{} \"{}\" {ngh}, {:.1} MB ({c:?})", c.name, c.title, c.bytes() as f64 / 1048576.0)
}

/// A scripted input (TOML): steps hold buttons from frame `at` for `frames` frames.
/// ```toml
/// [[step]]
/// at = 300
/// buttons = ["COIN"]
/// frames = 4
/// ```
#[derive(serde::Deserialize, Default, Clone)]
pub struct InputScript {
    #[serde(default)]
    pub step: Vec<Step>,
}

#[derive(serde::Deserialize, Clone)]
pub struct Step {
    pub at: u32,
    #[serde(default)]
    pub buttons: Vec<String>,
    #[serde(default = "one")]
    pub frames: u32,
    /// Repeat every this many frames ...
    pub every: Option<u32>,
    /// ... up to this frame (exclusive; required with `every`).
    pub until: Option<u32>,
}

impl Step {
    /// The step is held during `frame`.
    pub fn covers(&self, frame: u32) -> bool {
        match (self.every, self.until) {
            (Some(n), Some(end)) if n > 0 => frame >= self.at && frame < end && (frame - self.at) % n < self.frames,
            _ => frame >= self.at && frame < self.at + self.frames,
        }
    }
}

fn one() -> u32 {
    1
}

impl InputScript {
    pub fn load(path: &Path) -> anyhow::Result<InputScript> {
        let text = std::fs::read_to_string(path).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
        Ok(toml::from_str(&text)?)
    }

    /// The buttons held during `frame` (`durian_core::input`).
    pub fn buttons(&self, frame: u32) -> anyhow::Result<u32> {
        let mut held = 0;
        for s in &self.step {
            if s.covers(frame) {
                for b in &s.buttons {
                    held |= durian_core::input::bit(b).ok_or_else(|| anyhow::anyhow!("unknown button {b}"))?;
                }
            }
        }
        Ok(held)
    }
}

/// Runs `frames` frames with an input script, calling `each(frame_number, ng)` after each one
/// (frame numbers start at 1).
pub fn run_with_input(ng: &mut NeoGeo, script: &InputScript, frames: u32, mut each: impl FnMut(u32, &mut NeoGeo)) -> anyhow::Result<()> {
    for f in 0..frames {
        ng.set_input(script.buttons(f)?);
        ng.run_frame();
        each(f + 1, ng);
    }
    Ok(())
}
