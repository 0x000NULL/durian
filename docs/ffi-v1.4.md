# durian-ffi: CORE-ABI v1.4 (frozen 2026-10-12 at 05d9419)

**Status: FROZEN 2026-10-12 at 05d9419**, AGREED by fruit-basket-ios and fruit-basket-android
together. Any change from here is a new CORE-ABI revision, agreed the same way.
The one addition since, `fb_durian_set_name`, is a Durian extra outside CORE-ABI (the
`fb_nes_set_zapper` pattern) and does not touch the freeze.

This is how Durian (Neo Geo MVS/AES, Fruit Basket No. 21, prefix `fb_durian_`) maps onto
CORE-ABI as frozen in fruit-basket-ios `docs/CORE-ABI.md` (v1.3) and Fig's
`docs/ffi-v1.3.md` (0x000NULL/fig), plus the four additions a Neo Geo needs that v1.3 cannot carry.

v1.4 is additive in the v1.1 sense: no v1.0-v1.3 signature, layout or meaning changes, and the
shipped cores stay where they are. Durian implements:
- all of v1.0 and v1.1;
- none of v1.2 (one screen, no touch, no lid);
- of v1.3, the `FB_DISPLAY_ASPECT_4_3` flag, the input bits 12-16 (only 14, L3, is used) and the
  `FbFile` type;
- the calls below.

`fb_durian_abi_minor()` returns 4.

The new calls are Durian-only (`fb_durian_`), except `create_files`. It is named generically
because any later fruit whose game is a set of files (another arcade board) needs the same shape.

## What v1.3 already carries (no change needed)

**Inputs fit the 12+5-bit mask by position**, as the desktop frontend maps a pad (the Neo Geo
pad's arc: A at the bottom, B on the right, C on the left, D at the top):

| ABI bit | 0 A (east) | 1 B (south) | 2 Select | 3 Start | 4-7 | 8 R | 9 L | 10 X (north) | 11 Y (west) | 14 L3 |
|---|---|---|---|---|---|---|---|---|---|---|
| Neo Geo | B | A | SELECT | START | D-pad | (none) | **COIN** | D | C | **SERVICE** |

- Port 0 is player 1 and coin slot 1. Port 1 is player 2 and coin slot 2.
- COIN on L and SERVICE on L3 are where the desktop puts them (left bumper, left-stick click).
  The apps' on-screen pad shows a Coin button on L for an MVS.
- An AES has no coin slots, so it ignores bit 9. An MVS has no SELECT, so it ignores bit 2.
- Bits 8, 12, 13, 15 and 16 are ignored.

**Saves are the v1.0 `sram_*` calls.** `sram_size` is always 67584 bytes: the 2 KiB memory card,
then the MVS's 64 KiB backup RAM. That is exactly the desktop's `<set>.sav`, so a save moves
between the desktop and the apps as is. `sram_write` takes exactly that size, after create and
before the first frame. `sram_dirty` turns true when the game writes the card or the backup RAM.

**The picture is fixed and 4:3:** v1.1's `FbDisplay` plus v1.3's `FB_DISPLAY_ASPECT_4_3`.

## What v1.0 / v1.1 / v1.3 mean for Durian

| Call | Durian |
|---|---|
| `fb_durian_create(rom, len, bios, bios_len, out)` | A **`.neo`** file in memory (Durian's own test programs, the ABI golden, NeoSD conversions). `bios` is ignored: Durian has an HLE BIOS only and never takes a BIOS file; pass NULL/0. Anything else is `FB_ERR_ROM`. Zip sets use `create_files` (below) |
| `FbInfo` | `width 304, height 224`: the middle 304 of the LSPC's 320 columns, which games keep clear at the edges. `fps_num 15625, fps_den 264`: the 68000's 12 MHz over 264 lines of 768 cycles, about 59.1856 Hz. `sample_rate 48000`; `ports 2` |
| `FbDisplay` (v1.1) | base = max = 304 x 224. `tv_par 56/57`, so 304 x 56/57 : 224 is 4:3 for a v1.1 app that ignores the v1.3 flag. Flags `FB_DISPLAY_ASPECT_4_3` (fixed size) |
| `frame_size` (v1.1) | always 304 x 224 |
| `framebuffer` | 304 x 224 RGBA8888, A = 255, tightly packed. The LSPC's 15-bit colour plus the dark bit is expanded to the full 0-255 range (COMPAT "Colour conversion") |
| `audio_read` | 48 kHz stereo, resampled from the YM2610 mix's 44.1 kHz, paced by emulated cycles. The ring keeps 200 ms |
| `state_*` | Durian's format: `DURN`, the state version (5 today), the cart's identity (FNV-1a 64 of P and the NGH number), then the machine (bincode). **No cart ROM and no memory card**: about 285 KB (the work, video and sound RAMs, the chips' state and the 64 KiB backup RAM; measured on hello). **The memory card is not restored**: a load keeps the live card, so it never rolls a card save back. The backup RAM *is* machine state (bookkeeping, high scores, soft DIPs) and loads with the state, as on the desktop. Another game's state, another version's, or garbage is `FB_ERR_STATE` and changes nothing |
| `reset` | a power-on with the same cart. The save, the buttons and the v1.4 settings stay, and the power-on applies the v1.4 settings |

## v1.4 additions

### 1. Games made of several files (zip sets)

A Neo Geo game is a MAME-style set: a zip of chip dumps, and for a clone the parent's zip too.
Only the core's set database (generated from MAME's CC0 `hash/neogeo.xml`) knows how to put the
chips together, so the app cannot "unzip and pass the ROM" as v1.0 says. The app hands over the
files, and the core reads them through v1.3's `FbFile` type:

```c
// v1.4. Creates a core from a game made of several files.
//   files[0] is the game: a zip set, or a .neo (told apart by content, never by name).
//   files[1..] are only candidates for its parent; the core uses at most one of them, and
//   ignores the others. A game that needs no parent ignores them all.
// Refused (NULL returned, *out = FB_ERR_ROM):
//   - files[0] is neither a zip nor a .neo (4096 zero bytes included), or the zip is damaged;
//   - an unknown zip with no P ROM;
//   - a set with protection hardware (CMC, PCM2, SMA, PVC: post-v1.0);
//   - a missing chip (a clone whose parent is not among the candidates included) or a CRC
//     mismatch;
//   - the BIOS set (neogeo.zip), by member names and CRCs;
//   - a cart over the 96 MB budget (below).
// NULL files, count 0, or an FbFile with a NULL read is FB_ERR_ARG.
FbCore*  fb_<x>_create_files(const FbFile* files, size_t count, FbStatus* out);

// v1.4, core-less. The set name of the parent a zip needs ("mslug" for a clone of Metal Slug),
// so the app can flag a missing parent before create_files. "" when the zip needs no other
// file: it is not a clone, it is not a set the database knows, or it is a clone zip that
// already holds every chip. Reads only the zip's central directory, during the call.
// snprintf style, as v1.3's disc_id; 0 for a NULL file or a file that is not a zip.
size_t   fb_durian_parent_set(const FbFile* file, char* out, size_t cap);

// v1.4. The game's title as the set database names it ("Metal Slug - Super Vehicle-001"), or
// the .neo header's name. UTF-8, snprintf style.
size_t   fb_durian_title(const FbCore* core, char* out, size_t cap);

// v1.4. The game's identity, which apps key saves and states on. snprintf style.
size_t   fb_durian_game_id(const FbCore* core, char* out, size_t cap);
```

**FbFile here.** The v1.3 struct, with a stricter lifetime than v1.3's discs:
- every read happens on the calling thread, inside the call (`create_files` or `parent_set`);
- nothing is retained: not the array, the names, the ctx or the read function. When the call
  returns, the app may close every file;
- on any failure the core holds nothing.

A read error or a short read is a damaged file: `FB_ERR_ROM`, never a crash.

**How the core finds the game and its parent.** Never by file name:
- **The game** is the set that files[0]'s member CRCs (from the central directory) identify in
  the database: the set whose chips files[0] holds the most of. Its name decides only between
  sets that tie.
- **The parent**, for a clone missing chips, is the candidate whose member CRCs hold the
  missing chips. The candidates are tried in order, and the first that completes the set wins.
  So a parent renamed "Metal Slug 2.zip" or "MSLUG.ZIP" still works.
- **A candidate in files[1..] that the core does not use has only its central directory read,
  never its chips.** An app may pass `[game, the named parent if found, every other Neo Geo
  zip]` as a fallback; the cost of the unused ones is their central directories. A game that
  needs no parent reads no candidate at all.
- Where a name is compared at all (the tie above, and the BIOS set's `neogeo.zip`), it is
  compared ASCII case-insensitively, without directories, and without the ".zip" extension. An
  import-rename suffix (" 2", " (2)", "-2" before the extension) is also ignored.
- A zip no set matches is assembled from its chip names (homebrew: `*p1*` P, `*s1*` S, ...;
  ROM-FORMAT.md). Such a zip never uses a parent.

**game_id** is ASCII `[a-z0-9_-]`, at most 32 bytes, stable across runs and devices:
- a set the database knows: its canonical set name, never the file name ("mslug", even from
  "Metal Slug (1996).zip"). So an app's `mslug.sav` is the desktop's `<set>.sav`, byte for
  byte;
- anything else (a `.neo`, a homebrew zip): `neo-` then the cart's NGH number as 4 lowercase hex
  digits, then `-` and the FNV-1a 32 of the P ROM (68000 order) as 8 lowercase hex digits. For
  example "neo-0999-1a2b3c4d" (17 bytes). The P hash keeps two homebrew carts that share an NGH
  apart.

**The budget.** A cart over **96 MB** is refused. The check runs before anything is allocated:
from the database's region sizes for a known set, and from the central directory's uncompressed
sizes for an unknown zip. The budget covers every unencrypted commercial cart (the largest exit
title, KOF '96, is about 45 MB). Each chip is inflated straight into the cart's buffers, and
all inflate scratch is released before `create_files` returns. The core's own use beyond the
cart is about 2 MB.

**The zip reader.** It handles stored and deflate members only (`miniz_oxide`, MIT/Apache-2.0;
no `zip` crate, as CORE-ABI asks). It lives in durian-ffi; durian-core stays dependency-free
(ROM-FORMAT.md).

**Telling a Neo Geo zip from another fruit's** in an app's library (like the launcher's open
question in ROM-FORMAT.md): a zip whose members include a P-ROM chip name (`*.p1`, `*.sp2`,
`*.ep1`, `*-p1.*`) is a Neo Geo set. Skip `neogeo.zip`, and keep a P-ROM zip whole: never offer
its members.

### 2. MVS or AES, and the region

```c
// v1.4. The machine: system 0 = MVS (arcade: coins, backup RAM, soft DIPs), 1 = AES (home:
// START starts); region 0 = Japan, 1 = USA, 2 = Europe. Default MVS, USA.
// A power-on setting, as on the desktop:
//   - called before the first run_frame, it applies at once;
//   - after that, it applies at the next reset (the save stays).
// An unknown value is FB_ERR_ARG and changes nothing.
FbStatus fb_durian_set_machine(FbCore* core, uint32_t system, uint32_t region);
```

The region picks the game's language and censorship, and the AES/MVS choice picks the home or
arcade version of the game: the same cart behaves differently. That is why it is a setting, not
something to detect.

### 3. The calendar (MVS)

```c
// v1.4. The MVS's calendar chip (uPD4990A), set to this local time; it runs on emulated time
// from there. Same contract as fb_gba_set_rtc and fb_gb_set_rtc: the app passes local time
// after create and after every state_load (a state carries the chip as it was).
// Without a call the calendar starts at Mon 2026-10-12 12:00 (the headless default). An AES has
// no calendar, so the call does nothing there.
void     fb_durian_set_rtc(FbCore* core, int64_t local_unix_secs);
```

Blazing Star and Samurai Shodown II read it on an MVS.

### 4. The arcade cabinet (MVS)

```c
typedef struct FbDurianCab {
    uint32_t free_play;     // 1: START needs no credit
    uint32_t coins[2];      // coins for a credit, slot 1 and slot 2 (1-9)
    uint32_t credits[2];    // credits those coins buy (1-9)
    uint32_t demo_sound;    // 1: games play sound in their attract demo
} FbDurianCab;              // 24 bytes

// v1.4. The operator's settings. The default is the backup RAM's own: no free play, slot 1 one
// coin for one credit, slot 2 one coin for two credits, demo sound on.
// A power-on setting, as set_machine: written into the game's backup RAM before the boot reads
// it. Out-of-range values are FB_ERR_ARG and change nothing. On an AES only free_play has an
// effect.
FbStatus fb_durian_set_cab(FbCore* core, const FbDurianCab* cab);
```

Free play is what a phone wants most: no Coin button at all. It is a setting, not a default,
because the attract mode and "INSERT COIN" are part of the MVS experience the desktop keeps.

### 5. Extra (outside CORE-ABI): a zip's set name

```c
// Durian extra, core-less (as fb_nes_set_zapper, it is not part of CORE-ABI and needs no ABI
// round). The canonical name of the set the zip holds ("mslug" for "Metal Slug (1996).zip"):
// the setdb name, [a-z0-9_-], at most 32 bytes, as game_id. "" when the set is unknown, is the
// BIOS set, or is refused. Reads only the central directory, during the call; nothing is
// retained. snprintf style; 0 for a NULL file or a file that is not a zip.
size_t   fb_durian_set_name(const FbFile* file, char* out, size_t cap);
```

The apps index each zip once with it and pass exactly the right parent as `files[1]`. Passing
every zip as `files[1..]` stays valid. Test: a renamed copy of `durian-hello.zip` gives
"durianhello"; an unknown zip gives "".

## Rules

- **(a) Power-on settings** (`set_machine`, `set_cab`) are host settings: they survive `reset`
  and `state_load`. A loaded state runs as the machine it was made on, until the next reset
  brings the app's settings back. This is the desktop's rule ("from the next power-on").
- **(b) Host inputs** (the mask) survive `reset` and `state_load`, as v1.2 rule (d).
- **(c) States never roll the memory card back**, as v1.3's §6. The backup RAM loads with the
  state (it is the board's).
- **(d) The ABI never takes a BIOS.** `bios` is ignored everywhere, and the BIOS set is refused
  by name, by member names and by CRC.
- **Not in v1.4:**
  - the soft DIPs (each game's own settings menu); the desktop has them in Settings › This game,
    and a later revision can add a generic per-game settings call;
  - the memory card as its own slot (it is inside the save);
  - the second player's controller kind.

## Decisions (2026-10-12)

1. **The apps' default machine is MVS, USA**, as the desktop.
2. **Free play is off by default**, and a per-game toggle in the apps (`set_cab`).
3. **Zip sets go through `FbFile`**: nothing has to fit in memory
   twice, and it covers clones.

## Tests durian-ffi ships (`durian-ffi/tests/abi.rs`)

- NULL safety on every call; `abi_version` 1 and `abi_minor` 4.
- Garbage: 4096 zero bytes through `create` is `FB_ERR_ROM`; a non-zip file (4096 zero bytes, and
  a text file) as `files[0]` of `create_files` is `FB_ERR_ROM`; a truncated `.neo` and a damaged
  zip are `FB_ERR_ROM`.
- `info` and `display` as in the table; the frame is 304 x 224, A = 255, not one colour after
  hello draws, and its pointer never moves.
- 48 kHz within 2%. The state round trip; another game's state, another version's, a truncated
  one and garbage are `FB_ERR_STATE` and change nothing.
- The save: 67584 bytes only, the dirty flag, the card kept across a state load, the save across
  a reset.
- Buttons by position reach the board's inputs (COIN on L, SERVICE on L3) and survive a reset
  and a state load.
- `set_machine` before and after the first frame; `set_cab` reaching the backup RAM; `set_rtc`
  reaching READ_CALENDAR (Durian's `rtc` test program).
- `create_files` from in-memory callbacks, with the release's `durian-hello.zip` and
  `durian-helloc.zip` (below):
  - the parent alone, stored and deflated; `game_id` "durianhello" and the title;
  - **the `files[0]` rule:** the clone first and the parent second boots the clone, and the
    parent first boots the parent, with the clone ignored;
  - **a renamed parent** ("Durian Hello 2.zip") and **a case-mangled name** ("DURIANHELLO.ZIP",
    "DurianHelloC.Zip") change nothing;
  - the clone alone (no parent among the candidates) and a missing chip are `FB_ERR_ROM`, and so
    are a CRC mismatch, a protected set's chips and the BIOS set's member names;
  - **over budget:** a zip whose central directory declares more than 96 MB is `FB_ERR_ROM`
    before any member is read (the test's read callback counts the bytes it serves);
  - **`parent_set`:** "durianhello" for the clone, "" for the parent, for a homebrew zip and for
    a `.neo`, and 0 for a non-zip; truncation and the NUL for small caps;
  - `game_id` for a `.neo` and a homebrew zip, in the fallback form;
  - no read after the call returns, and none at all after a refusal is decided.

With `DURIAN_ROMS` set, the six exit sets also go through `create_files`.

## The goldens and the release assets

Each value is the FNV-1a 64 (offset basis cbf29ce484222325, prime 100000001b3) of the 304 x 224
x 4 framebuffer bytes after 60 `run_frame` calls with no input, with the defaults (MVS, USA).

| Asset (every `v*` release, each with a `.sha256`) | Through | game_id | Golden |
|---|---|---|---|
| `durian-hello.neo` (Durian's MIT `tests/roms/bin/hello.neo`) | `create` | `neo-0999-eb6fa13e` | `fef1117855f638ce` (approved 2026-10-12) |
| `durian-hello.zip`: the same chips as a set, `durianhello` | `create_files` | `durianhello` | the same frame: `fef1117855f638ce` |
| `durian-helloc.zip`: a clone, `durianhelloc` (parent `durianhello`), holding only its own P ROM, whose greeting reads differently | `create_files` with `durian-hello.zip` as `files[1]` | `durianhelloc` | `b2801006ca10cdde` (proposed; frame sent for review) |
| `durian-hello.NOTICE.txt` (MIT, what the files are) | | | |

The two test sets are Durian's own programs, not MAME's. They join the set database from a small
hand-written list, `scripts/setdb-durian.txt`, which `make-setdb.py` appends after the generated
CC0 entries. Their titles are "Durian Hello" and "Durian Hello (clone)". A generator in
durian-test builds both zips deterministically (fixed timestamps, member order and compression),
and a test pins their sha256s and boots them, as `fig-make-test-disc` does for Fig's test disc.

## Implementation notes (durian-ffi)

These are choices the frozen text leaves open, as implemented and tested in
`durian-ffi/tests/files.rs`. None of them changes the ABI.

- **The game needs a P chip.** The set `files[0]` names must have at least one of its P-ROM
  chips among `files[0]`'s members. A zip whose CRCs match only a set's S, M, V or C chips (a
  homebrew reusing a sound driver, say) is assembled from its chip names instead.
- **Ties** between sets holding the same number of chips go to the one whose name matches
  `files[0]`'s stem, then to a parent over a clone.
- **Memory.** Each chip is inflated through a 64 KiB window into a buffer of the chip's size,
  copied into the cart's region, and freed before the next chip. The peak is therefore the cart,
  one chip, and 64 KiB (not "straight into the cart's buffers", which the database's
  interleaved layouts do not allow without a second copy). Everything but the cart is freed
  before `create_files` returns.
- **The end record** is looked for in a zip's last 22 bytes first, and in its last 64 KiB only
  when the zip has a comment. So for an unused candidate, the reads are its first 4 bytes (the
  magic), the end record and the central directory.
- **Refused before any chip is read:** the BIOS set, a protected set, a cart over budget, and a
  missing parent.
- **Zip64 and encrypted members** are `FB_ERR_ROM`. No Neo Geo set needs them.
- **The calendar across a reset.** A reset re-seeds the calendar the app set, plus the emulated
  time since (frames x 264/15625 s), so the app need not call `set_rtc` again after `reset`.
- **`sram_write`** powers the machine on again from the restored save, since the boot reads the
  backup RAM. A restore before the first frame is therefore exactly a cold boot with that save.
- **`fb_durian_create`** (a `.neo` in memory) and `create_files` with a `.neo` give the same
  game_id and the same frame.

## History

- 2026-10-12: draft (M6), sent for review (3360179).
- 2026-10-12: both apps agreed, subject to changes. Decided: MVS/USA by default and free play
  off by default, and zip sets through `FbFile`. Revision 2 adds:
  - `files[0]` is the game, and the rest are only parent candidates;
  - the parent is found by member CRCs, never by name; names compare case-insensitively,
    ignoring directories and an import-rename suffix;
  - the core-less `fb_durian_parent_set`;
  - the budget is checked from the central directory before any allocation, and the scratch is
    released before return;
  - `game_id` is the canonical set name, `[a-z0-9_-]`, at most 32 bytes, with a fallback form;
  - stricter `FbFile` lifetimes (nothing retained);
  - the state size;
  - the garbage cases and the new tests;
  - the release assets (the hello set and a clone pair).
- 2026-10-12: iOS agreed revision 2 (4eb769c), adding: an unused candidate has only its central
  directory read, never its chips. iOS confirmed that `parent_set` returns "" for a merged clone.
- **Frozen 2026-10-12 at 05d9419; AGREED by iOS and Android.**
- 2026-10-12: a Durian extra outside CORE-ABI, asked for by Android and accepted:
  `fb_durian_set_name` (below, "Extras").
