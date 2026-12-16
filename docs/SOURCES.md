# Sources

Durian is a from-scratch Neo Geo emulator. This file lists every source used, every
third-party crate with its licence, and every exposure. Keep it current from day 1.

Most of the code is written by an AI coding agent. The lists below are the rules it worked
under: what it could open and what it could not. They cover what was read while the code was
written. What a model saw in training can't be checked the same way.

## Allowed sources
- **NeoGeo Development Wiki** (wiki.neogeodev.org): the primary reference for the memory map,
  LSPC, the fix layer, the BIOS calls, the cart header, the Z80 protocol and the memory card.
- The **YM2610** application manual and datasheets.
- The **Motorola 68000** and **Zilog Z80** manuals.
- SNK's developer documents.
- Test-program and homebrew sources whose licences allow it (ngdevkit samples and others; each
  one is listed below with its licence before it is fetched).

## Off-limits (no source, no diffs, no reading their code)
MAME's neogeo drivers; FinalBurn Neo / FBA; Geolith; NeoCD/SDL; NeoRAGEx; Kawaks; Nebula;
ares; GnGeo; **any BIOS dump or BIOS disassembly (UniBIOS included)**; ymfm, MAME's fm.cpp
or any other YM2610 emulator.

**Wiki pages derived from an off-limits source are off-limits too** (the rule since
2026-10-12). The wiki as a whole is allowed, but a page that says its content comes from MAME's
drivers or devices (`sma.cpp`, `prot_pvc.cpp`, the neogeo drivers and the like) or from another
off-limits source is not opened. Known so far: "NEO-SMA", "NEO-PVC" and "ADPCM codecs" (all in
Exposures). The CMC, SMA and PVC chips are treated as needing other sources after v1.0. Whether
MAME-derived documentation is ever acceptable is an open question, to be settled when that work
comes up.

**The one exception: "Sprite shrinking" (decided 2026-10-12: kept).** The page says its horizontal-shrink table is "info from MAME's source,
matches the real hardware". Durian's `HSHRINK` (16 masks, 256 bits of hardware behaviour) and the
L0 format and worked example came from it at M2, before the ruling above, and were disclosed and
accepted then. They stay. Nothing new is taken from that page. The L0 rule stands on its own CRC
proof (below).

Durian never asks for, searches for or downloads `neogeo.zip`, `sp-s2.sp1`, `sfix.sfix`,
`sm1.sm1` or `000-lo.lo`. The 68000 BIOS is HLE; the fix font is Durian's own; the L0 zoom
table is generated from its documented definition; the cart's M1 replaces SM1.

## Copied code
| What | From | Commit | Notes |
|---|---|---|---|
| 68000 (`durian-core/src/cpu/m68k/` mod.rs, decode.rs, exec.rs, disasm.rs) | Plum `plum-core/src/cpu/m68k/`, MIT, same author | a761fcf (2026-10-12) | copied byte for byte, never edited here or in Plum (sha256 mod.rs 6585381a..., decode.rs 6e1deec5..., exec.rs da8b5258..., disasm.rs e91b5054...). Plum's sources: the M68000 Programmer's Reference Manual and User's Manual; where they are silent, rules fitted to the SingleStepTests data and commented in place (address-error frames, partial updates, bus order, DIVS/CHK timing). The SST m68000 data was recorded from MAME's microcoded 68000 (its README); Plum read only the data and its decode.py format script. Harness renamed only: `plum-test/tests/singlestep.rs` -> `durian-test/tests/singlestep_m68k.rs`, `sst-pin.txt` -> `sst-m68k-pin.txt` |
| OPN FM synthesis (`durian-core/src/audio/opn/` mod.rs, tables.rs; `scripts/make-opn-tables.py`) | Plum `plum-core/src/opn/` and `scripts/make-opn-tables.py`, MIT, same author | 381062c (2026-10-12; Plum CI 38308739181 green) | approved on 2026-10-12. Copied byte for byte, never edited here or in Plum (sha256 mod.rs 07b57df9..., tables.rs 185f3521..., make-opn-tables.py 1f36cf9a...). The script is kept as the record of how tables.rs was made; it writes Plum's tree. Plum's sources (its SOURCES): the YM2612 and YM2608 (OPNA) application manuals, and published die analyses of the Yamaha OPL/OPN family (the log-sin and exp tables, the envelope counter, attenuation and output widths). No emulator source was opened. The YM2610 wiring around it (`audio/ym2610.rs`: channels 2, 3, 5 and 6 are the core's 1, 2, 4 and 5; register 27h's channel-3 mode; the mix) is Durian's |
| Z80 (`durian-core/src/cpu/z80/` mod.rs, ops.rs, tests.rs) | Cherry `cherry-core/src/cpu/z80/`, MIT, same author | f0dc448 (2026-10-12) | copied byte for byte, never edited here or in Cherry (sha256 mod.rs 2960e375..., ops.rs 13695514..., tests.rs 49c010cb...). With it, renamed only (cherry -> durian): `cherry-test/src/cpm.rs` -> `durian-test/src/cpm.rs`, `tests/singlestep.rs` -> `tests/singlestep_z80.rs`, `tests/zex.rs`, `scripts/fetch-tests.*`, `sst-pin.txt` -> `sst-z80-pin.txt` |
| The desktop frontend (`durian-frontend/src`, `tests/headless.rs`, `assets/drawings/tv-library.svg`, `pencil-ring.svg`) | Fig `fig-frontend/`, MIT, same author | 98daaca (2026-10-08) | copied, then adapted for the Neo Geo (the glue, input, settings, the pause panel's Coin row, the Neo Geo pad drawing `controller-controls.svg` drawn for Durian, the library's set titles). Frontend code on the shared fruit-basket crates (basket-ui, basket-app, basket-build v0.6.0, MIT, same author); no emulator source in it |

## Data sources
| Data | Source | Licence | Use |
|---|---|---|---|
| Neo Geo set database | MAME `hash/neogeo.xml` (software list) | CC0-1.0 (header of the file) | cart chip names, sizes, CRC32/SHA-1, load layout and slot features, turned into `durian-core/src/cart/setdb.txt` by `scripts/make-setdb.py` (pinned in `scripts/setdb-pin.txt`). Data only; no MAME source code read. **Approved on 2026-10-12** as a public dat description |
| NeoGeo Development Wiki | wiki.neogeodev.org, mirrored as wikitext into `tools/ref/neogeodev` (gitignored) by `python scripts/mirror-wiki.py tools/ref/neogeodev` (MediaWiki API, all non-redirect ns-0 pages, 617 on 2026-10-12) | Public Domain (the wiki's rights info) | the primary hardware reference. Its colour converter script (MediaWiki:Common.js `cconv`) gave the dark-bit rule. Its horizontal-shrink table is credited on the wiki to MAME and to hardware; Durian takes it from the wiki only |
| YM2610 datasheet (translated, 9 pages) and the application manual (English translation) | Yamaha documents | the register maps, the timer, LFO, PMS/AMS and level figures, and **the official ADPCM-B decoder** (datasheet p. 7), which `audio/adpcm.rs` follows |
| NEC uPD4990A datasheet (the public chip datasheet) and the wiki's REG_RTCCTRL / REG_STATUS_A bits | NEC document; the wiki is Public Domain | the serial command set, the 52-bit chain, the time register's layout and the time-pulse rates in `durian-core/src/rtc.rs` |
| Dialogic/OKI ADPCM (the published 49-entry step table and the index adjustments -1 -1 -1 -1 2 5 7 9) | public algorithm (Dialogic application note) | ADPCM-A decoding (the YM2610 documents don't give its decoder) |
| Durian's 8x8 font | drawn for Durian in `scripts/make-font.py` | MIT | the SFIX replacement and the test programs' S ROM (`durian-core/src/video/font.bin`) |
| Durian's test sets `durianhello`, `durianhelloc` | made for Durian from `tests/roms/bin/hello.neo` (`scripts/setdb-durian.txt`, appended to setdb.txt; `durian_test::test_sets`) | MIT | the release's durian-hello.zip and durian-helloc.zip: the apps' CIs test sets and parents with them. Not MAME data |
| Durian's HOW_TO_PLAY screen | drawn for Durian in `scripts/make-howto-tiles.py` on the wiki's tilemap and palette roles ("HOW TO PLAY", Public Domain) | MIT | SFIX pages 7-8 (`durian-core/src/video/howto.bin`); the SFIX's opaque and 8x16 fonts are made from Durian's font in Rust |

## Test data
| Data | Licence | Pin |
|---|---|---|
| SingleStepTests/z80 | MIT | `scripts/sst-z80-pin.txt` (ebe1875d) |
| SingleStepTests/m68000 | MIT | `scripts/sst-m68k-pin.txt` (64b25311) |
| zexdoc.com, zexall.com (Frank D. Cringle) | GPL-2.0 (test programs, run, never linked) | agn453/ZEXALL 8f71d418, SHA-256 in `scripts/fetch-tests.*` |

## Third-party crates
| Crate | Licence | Used by |
|---|---|---|
| serde, bincode (optional, `savestate`) | MIT/Apache-2.0 | durian-core |
| anyhow, clap, toml | MIT/Apache-2.0 | durian-test, durian-frontend |
| xxhash-rust | BSL-1.0 | durian-test (frame hashes) |
| png | MIT/Apache-2.0 | durian-test |
| zip (deflate: flate2, miniz_oxide, crc32fast) | MIT / MIT-Apache-2.0 / MIT-Zlib-Apache-2.0 | durian-test (zip sets); durian-ffi's tests (dev) |
| miniz_oxide (inflate only) | MIT/Apache-2.0/Zlib | durian-ffi: zip sets through `FbFile` (its own central-directory reader, `durian-ffi/src/zip.rs`; no zip crate, as CORE-ABI asks) |
| serde_json (dev) | MIT/Apache-2.0 | the SST tests |
| sha1_smol, sha2 (dev) | BSD-3-Clause / MIT-Apache-2.0 | durian-test tests |
| basket-ui, basket-app, basket-build (fruit-basket v0.6.0) | MIT (same author) | durian-frontend |
| minifb, gilrs, cpal (via basket-app), tiny-skia, dirs, chrono | MIT and/or Apache-2.0 (tiny-skia BSD-3-Clause) | durian-frontend |
| windows-sys | MIT/Apache-2.0 | durian-frontend (Windows) |

## Toolchains (build tools only; nothing of theirs is in the programs)
| Tool | Licence | Use |
|---|---|---|
| ngdevkit-toolchain (m68k-neogeo-elf GCC 15 + binutils, SDCC's sdasz80/sdldz80), the Ubuntu 24.04 .deb pinned in `scripts/rom-toolchain-pin.txt` | GPL (tools); libgcc under the GCC runtime exception | builds `tests/roms` in Docker. **Only the compilers are used.** ngdevkit's own runtime (crt0, libngdevkit), its open-source BIOS (nullbios) and its sound driver (nullsound) are LGPL and are **neither linked nor read**: Durian's test programs have their own MIT crt0, header, linker script and M1 (`tests/roms/common`), so they stay MIT and Durian's HLE BIOS stays clean of nullbios |

## Derived: the L0 rule

The L0 shrink table is generated (`durian-core/src/video/l0.rs`); no LO dump was obtained or read.

- **The format** comes from the wiki ("L0 ROM", "Sprite shrinking"): 256 tables of 256 bytes,
  entry = tile << 4 | row, $FF past the height, and the bottom half read backwards.
- **The selection rule** was derived on 2026-10-12. A small search
  over structured candidates (a row-level order x a tile-level order, each one of nine 16-entry
  permutations: identity, reversed, bit-reversed, bit-reversed XOR 8/15/7, the wiki's
  horizontal-shrink order and its variants) was checked against two things:
  - the wiki's worked example (shrink $1B: lines 0, 8, 16 ... 232, 248);
  - **the CRC32 the wiki publishes for the LO chip's dump (5A86CFF2)**. A hash, not the data.
- **Result.** Exactly one candidate reproduces the CRC: line `s` is kept at shrink `z` when
  `reverse8(s ^ $88) <= z`, with the 64 KiB table repeated to 128 KiB as the dump is. The tests
  pin both the example and the CRC.
- The wiki's "Ngscaling.png" diagram (kept rows 1, 2, 4, 5 ... for "Zoom 0.625 ?") is hand-drawn
  and does not match; it was not used.

## Exposures
- **2026-10-12, `.neo` format.** Read `neo/file.go` and `neo/rom.go`, and the generic
  `commonPReader`/`commonCReader` functions in `neo/mame.go`, of
  `github.com/bodgit/terraonion` (BSD-3-Clause), a NeoSD file converter, not an emulator, to
  learn the `.neo` header layout and the flat P/C byte order. Facts taken: the 4096-byte
  little-endian header (ROM-FORMAT.md), P stored as dumped (word byte-swapped) with a 2 MB P1's
  halves already exchanged, C byte-interleaved per chip pair. The package's `cmc.go`,
  `pcm2.go`, `cthd.go`, `misc.go` (decryption) and its generated MAME game table were **not**
  read.
- **2026-10-12, the wiki's "CONTROLLER SETUP" page** shows 6 lines of hex bytes from a system ROM
  (a table at $C16A44). They were seen in a grep of the mirror and are **not used**. The page's
  prose (the device checks and the status bytes) is ordinary documentation. The wiki's "System
  ROM tables" page (BIOS data tables) and its Neopen BIOS / Universe BIOS pages are not read:
  Neopen is an open-source BIOS reimplementation, and is left alone for the same reason as
  nullbios.
- **2026-10-12, the wiki's "System ROM" page** lists the CRC32/SHA-1 of 15 system ROMs (noted
  there as copied from MAME's driver). Durian keeps the CRC32s only, to refuse BIOS zips
  (`set::BIOS_CRCS`); no ROM is fetched or read.
- **2026-10-12, the wiki's "ADPCM codecs" page.** The wiki mirror holds this page, and its
  ADPCM-A encoder/decoder (C#) is labelled "Inspired by Mame" and "Mame copy-pasta". It was read
  before the label was noticed. Durian's ADPCM-A follows the Dialogic/OKI algorithm instead; it
  differs where that page differs (it clamps the 12-bit accumulator rather than wrapping it, and
  it sums step fractions rather than computing (2n+1)*step/8). COMPAT "YM2610" records the
  choice.
- **2026-10-12, ngdevkit README and `runtime/ngdevkit-crt0.S` licence header.** Read the README
  (install routes, licence) and the first 40 lines of crt0 (its licence header and the start of
  its vector table) to decide whether to link it. Decision: do not link or read ngdevkit's
  runtime; write Durian's own.
- **2026-10-12, the wiki's "NEO-SMA" and "NEO-PVC" pages** (M7, the refused-cart report). Read
  their openings: what each chip is, the boards and titles that carry it, SMA's LFSR taps and
  bank-switch registers, and PVC's bank and colour-packing registers. Both pages say their
  information comes from MAME's `sma.cpp` / `prot_pvc.cpp` device sources, which are off-limits.
  Nothing from them is in Durian; COMPAT uses only the facts that these chips bank the P ROM and
  add protection. **Before any post-v1.0 SMA/PVC work, whether these MAME-derived wiki pages
  count as allowed must be settled.**
