# ROM format: how Durian loads Neo Geo games

Status: **FINAL, 2026-10-12.** The proposal below was accepted, with
the CC0 software list as a public dat description: MAME-style zip sets first, `.neo` alongside,
one internal `Cart`, Durian's own test programs as `.neo`. How a Neo Geo set is told apart
from another fruit's zipped cart is closed too: launcher v1.4.0's `members` field (the last
section).

## The short answer

Load **both**, behind one internal `Cart` (P, S, M, V1, V2, C as flat, linear byte arrays):

1. **MAME-style zip sets** (`mslug.zip`, `kof96.zip`, ...) are the primary format, because that
   is what RomM is almost certainly holding (to confirm: see "Questions about the ROM library"). The set
   database comes from **MAME's Neo Geo software list, `hash/neogeo.xml`, which is licensed
   CC0-1.0**: a data file describing each cart's chips, sizes, CRC32/SHA-1 and load layout. It is
   not driver source, and Durian never reads MAME's `neogeo` drivers.
2. **`.neo`** (TerraOnion NeoSD) as the second format: one file, 4 KB header, no database
   needed. It costs about 60 lines and covers people who already converted their sets, and
   decrypted encrypted carts after v1.0.

Recommendation: decide **zip sets first, `.neo` alongside**. Durian's own test programs
(`hello` included) ship as `.neo`, because one file is what the iOS and Android CIs bundle
most easily.

## Format 1: `.neo`

The layout comes from the NeoSD tool chain's public format description (the BSD-3-Clause Go
package `github.com/bodgit/terraonion/neo`, a converter and not an emulator; see CLEAN-ROOM).
All fields are little-endian.

| Offset | Size | Field |
|---|---|---|
| 0x000 | 3 | `"NEO"` |
| 0x003 | 1 | version, must be 1 |
| 0x004 | 6 x u32 | sizes of P, S, M, V1, V2, C in bytes |
| 0x01C | u32 | year |
| 0x020 | u32 | genre (0 Other ... 10 Puzzle) |
| 0x024 | u32 | screenshot index |
| 0x028 | u32 | NGH number |
| 0x02C | 33 | name, NUL-padded |
| 0x04D | 17 | manufacturer, NUL-padded |
| 0x05E | 4002 | zero padding (the header is 4096 bytes) |
| 0x1000 | | P, S, M, V1, V2, C data, back to back, nothing after |

The data is already in "flat" order:
- **P** is in 68000 address order with every 16-bit word byte-swapped (the same byte order as
  the chip dumps), so Durian swaps it once at load. The 2 MB first-chip half-swap (below) is
  already undone.
- **C** is already paired: bytes alternate odd chip, even chip (c1, c2, c1, c2 ...), and the
  pairs follow one another.
- **V1** is the ADPCM-A region; **V2** is the ADPCM-B region, empty on carts that share one
  V-ROM bus.

Checks at load: the magic and version, the sizes add up to the file length, P is a non-zero
multiple of 2, C a multiple of 128 (a whole sprite tile), S a multiple of 32 (a whole fix
tile). Encrypted carts converted by NeoBuilder are stored **decrypted**, which is how `.neo`
could open those titles after v1.0 without Durian implementing CMC/PCM2/SMA decryption.

## Format 2: MAME-style zip sets

A set is a zip of chip dumps named per game (`201-p1.p1`, `201-s1.s1`, `201-m1.m1`,
`201-v1.v1`, `201-c1.c1` ...). Names and the chip layout vary per cart, so a set needs a
database. The software list has, per cart:
- the **dataareas**: `maincpu` (P), `fixed` (S), `audiocpu` (M), `ymsnd:adpcma` (V1),
  `ymsnd:adpcmb` (V2, 21 carts), `sprites` (C), plus `audiocrypt`/`mcu` on protected carts;
- each ROM's **name, size, CRC32, SHA-1, offset and load flag**: `load16_word_swap` (P),
  `load16_byte` (C pairs), `continue` (the 2 MB P1 whose halves are swapped: Metal Slug and
  Samurai Shodown II both use it), `fill`, `ignore`, `load32_*` (a few bootlegs);
- a **slot feature** naming special cart hardware: `cmc42_*`, `cmc50_*`, `pcm2_*`, `sma_*`,
  `pvc_*`, `k2k2_*`, `boot_*`, `rom_*`. No slot feature means a plain cart.

**The plan:**
- `scripts/make-setdb.py` turns a pinned copy of `neogeo.xml` (commit and SHA-256 in
  `scripts/setdb-pin.txt`) into `durian-core/src/cart/setdb.txt`: one compact line per ROM, about
  2,300 lines. It is committed, and a test checks it is current.
- The loader matches **by CRC32 first, then name**, so renamed files and the arcade
  (non-softlist) zips, which use the same chip dumps under the same names, both work. Clones
  look in the parent set's zip in the same folder when a chip is missing.
- A set with a slot feature is refused with a clear message: "this cart uses NEO-SMA
  protection; not supported before v1.0".
- An unknown zip (homebrew) falls back to a name-pattern guess (`*p1*` = P, `*s1*` = S,
  `*m1*` = M, `*v1*`/`*v2*` = V, `*c<n>*` = C, paired by number). That is what the NeoSD
  converter does too, and it fits ngdevkit's output.
- Zip inflation lives in `durian-test`, the frontend and `durian-ffi` (`zip`/`miniz_oxide`, MIT
  and Apache-2.0), never in `durian-core`, which stays dependency-free and takes six byte
  slices.

## The exit titles

All six are plain carts: no slot feature, no `audiocrypt` area, nothing encrypted.

| Title | Set | P | Layout notes |
|---|---|---|---|
| Metal Slug | `mslug` | 2 MB | one 2 MB P1, halves swapped (`continue`); 16 MB C |
| Samurai Shodown II | `samsho2` | 2 MB | one 2 MB P1, halves swapped |
| The King of Fighters '96 | `kof96` | 3 MB | P1 1 MB + SP2 2 MB (bank-switched); 32 MB C |
| Blazing Star | `blazstar` | 3 MB | P1 + SP2 2 MB (bank-switched); 32 MB C |
| Puzzle Bobble | `pbobblen` | 512 KB | one EP1 |
| Top Hunter | `tophuntr` | 2 MB | P1 + SP2 1 MB (bank-switched) |

So **the encrypted-cart rule does not affect any exit title.** In the software list, 82 of
307 carts carry a slot feature (bootlegs included). The CMC42/CMC50 ones (KOF '99, Garou, Metal Slug 3, KOF 2000
and 2001, Metal Slug 4 and 5, Rage of the Dragons, SVC and others) are post-v1.0 unless RomM's
sets are already decrypted.

## Memory budget

Neo Geo carts are loaded whole: the C-ROM is read at random by the sprite path every line,
and Durian pre-decodes nothing at load. Sizes for the exit titles: P 0.5-3 MB, V 3.5-10 MB, C
5-32 MB, about **45 MB peak for KOF '96**. The largest commercial carts (KOF 2003, SVC) reach
about 700 MB unpacked, but all of them are encrypted, so they are post-v1.0. For mobile:
budget **96 MB for the cart at v1.0** (every unencrypted title fits), plus about 2 MB for the
system. Zips are inflated straight into the final buffers (one copy, no temp files).

## Questions about the ROM library (2026-10-12)

1. **The filenames RomM has for the six exit titles** (a `fetch_classic5.py --dry` line each is
   enough): are they `mslug.zip`-style MAME sets, `.neo`, or something else (Darksoft, `.7z`)?
2. **Split or merged?** For the clones (none of the six is a clone in the software list, but
   arcade dats may differ), is each parent set's zip there too?
3. Does RomM have a `neogeo.zip` BIOS set beside the games? Durian never opens it. If it is
   there, the library must skip it rather than list it as a game.
4. Is the use of the CC0 `hash/neogeo.xml` acceptable as "public dat descriptions" under the
   clean-room rule? It sits in MAME's repository, but it is a separately licensed data file,
   not the `neogeo` drivers.

## Answers (2026-10-12)

- RomM keeps Neo Geo games in its MAME-set "arcade" platform (id 83). The six exit titles are
  complete parent zips with MAME chip names (`201-p1.p1`, `214-p2.sp2`, pbobblen's `d96-07.ep1`);
  RomM holds no `.neo`.
- `neogeo.zip` (the BIOS set) sits beside the games in RomM. It is never fetched; Durian refuses
  it (`CartError::Bios`) by name (`neogeo.zip`), by member names (`sfix.sfix`, `sm1.sm1`,
  `000-lo.lo`, `*.sp1`, `uni-bios*`), and by member CRC32. The wiki lists the CRCs of the 15
  known system ROMs, SFIX and LO (`set::BIOS_CRCS`). Durian only compares those hashes; it never
  reads a matching file. A zip that matches no set and holds no P ROM is refused anyway ("no P
  ROM among the files").

## The launcher's mapping: which zips are Durian's (CLOSED: live in launcher v1.4.0)

**Decided and shipped (2026-10-13).** The recommendation below was accepted.
Launcher v1.4.0 reads the feed's `members` field, and Durian's feed entry is live with
`ext: [".neo"]`, `archives: [".zip"]` and the nine suffixes below. The launcher also takes a
Neo Geo zip's code from its stem, for compat matching.

**How the launcher worked before v1.4.0** (from launcher `library.rs` `plays`): a feed
entry with `archives: [".zip"]` claims a zip when the name of one of its members (read from the
central directory) ends with one of the fruit's `ext`, lowercased, plain `ends_with`. A Neo Geo
set has no single game extension: its members are chips. `ext: [".neo"]` alone claims no MAME
set, and `.zip` in `ext` would claim every system's zips.

**Measured** over the set database (MAME's CC0 software list, `setdb.txt`): the 212 sets Durian
plays, plus `durianhello` and `durianhelloc`. Each set is checked twice: as a full zip (every
chip: RomM's non-merged sets) and, for the 66 clones, as a split zip (only the chips whose CRC
is not in the parent's). A merged zip holds its parent's chips, so it is covered whenever the
parent is.

| Member suffixes | Full sets (214) | Split clones (66) |
|---|---:|---:|
| `.p1 .m1 .s1 .c1` | 183 | 40 |
| plus `-p1.bin -m1.bin -c1.bin` | 213 | 56 |
| **plus `.ep1 .sp2` (recommended)** | **213** | **63** |

- The `-*.bin` suffixes cover the modern releases that name every chip `<game>-p1.bin`
  (Bad Dudes, Double Dragon, Eye of the Typhoon, Gladmort, Neotris, Violent Vengeance and the
  like): 30 full sets.
- `.ep1` and `.sp2` cover split clones that hold only their own EPROM P chips (aof2a, fatfurspa,
  kof95a, kof96a, rbff1a; fightfeva and samshoh hold a `.sp2`).
- Not covered: `pbobblenb`, a bootleg whose chips are named `u7`, `um1` and so on (full and
  split), and the split zips of `kof97pls` (`kf97-p1p.bin`) and `wh2h` (`057-pg1.p`). Their full
  zips are covered. That is 1 full set and 3 split clones of 280 zips.
- **No BIOS member matches** (`sp-s2.sp1`, `sfix.sfix`, `sm1.sm1`, `000-lo.lo`: the closest,
  `.sp1`, is not `.sp2`). So `neogeo.zip` is never offered as a game. Durian refuses it anyway
  (`is_bios_set`, by name and by CRC).
- **Other systems.** No other fruit's dumps are named like Neo Geo chips (`.p1`, `.m1`, `.s1`,
  `.c1`, `.ep1`, `.sp2`, `-p1.bin`). The risk is a MAME arcade zip of another board with chips
  named `*-p1.bin`. Durian would then refuse it with the reason (a zip that matches no set and
  holds no P ROM: "no P ROM among the files"). No fruit claims MAME arcade zips today.

**The rule (shipped).** One small launcher change: an optional feed field read only for
archives, `members: [".p1", ".m1", ".s1", ".c1", "-p1.bin", "-m1.bin", "-c1.bin", ".ep1",
".sp2"]`. A zip is claimed when one of its member names ends with a `members` suffix. Durian's
entry keeps `ext: [".neo"]` and `archives: [".zip"]`. The suffixes must not go into `ext`
itself: `ext` also claims loose files, so a folder of loose chips would show every `.p1` and
`-p1.bin` as a game, which Durian cannot open alone.

A shipped name list (claim a zip whose central directory matches a set in Durian's CRC list) was
considered and rejected: it puts Durian's set database (about 3,700 CRCs) in the
launcher, and it misses homebrew that is not in MAME's list.

**Not covered by the mapping:** `pbobblenb`, and the split zips of `kof97pls` and `wh2h`. They
still play from Durian's own window: its library lists every `.zip` in its folders (except
`neogeo` and `aes`) and identifies the set by CRC when it opens. In the launcher, they stay
unclaimed. A clone zip is claimed like any other zip, and its parent zip shows as its own game.

The launcher's "code = zip stem" for compat matching shipped in v1.4.0 too (COMPAT "How the
launcher sees a set").
