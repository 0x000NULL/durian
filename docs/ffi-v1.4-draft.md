# durian-ffi: CORE-ABI v1.4 (DRAFT, 2026-10-12)

**Status:** a draft, to agree with fruit-basket-ios and fruit-basket-android.
Nothing here is frozen until they agree.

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
| `state_*` | Durian's format: `DURN`, the state version (5 today), the cart's identity (FNV-1a 64 of P and the NGH number), then the machine (bincode). **The memory card is not restored**: a load keeps the live card, so it never rolls a card save back. The backup RAM *is* machine state (bookkeeping, high scores, soft DIPs) and loads with the state, as on the desktop. Another game's state, another version's, or garbage is `FB_ERR_STATE` and changes nothing |
| `reset` | a power-on with the same cart. The save, the buttons and the v1.4 settings stay, and the power-on applies the v1.4 settings |

## v1.4 additions

### 1. Games made of several files (zip sets)

A Neo Geo game is a MAME-style set: a zip of chip dumps, and for a clone the parent's zip too.
Only the core's set database (generated from MAME's CC0 `hash/neogeo.xml`) knows how to put the
chips together, so the app cannot "unzip and pass the ROM" as v1.0 says. The app hands over the
files, and the core reads them through v1.3's `FbFile` callbacks:

```c
// v1.4. Creates a core from a game made of several files: a zip set, and for a clone also its
// parent's zip (found by the parent's set name, e.g. "mslug.zip"). A lone .neo also works.
// Extra files are ignored. FbFile and its lifetimes are v1.3's, except that the core reads
// everything during this call and keeps no ctx afterwards: after create_files returns, the
// app may close every file.
// Refused (NULL returned, *out = FB_ERR_ROM):
//   - an unknown zip with no P ROM;
//   - a set with protection hardware (CMC, PCM2, SMA, PVC: post-v1.0);
//   - a missing chip or a CRC mismatch;
//   - the BIOS set (neogeo.zip).
// Larger than the cart budget (below) is FB_ERR_ROM too.
FbCore*  fb_<x>_create_files(const FbFile* files, size_t count, FbStatus* out);

// v1.4. The game's title as the set database names it ("Metal Slug - Super Vehicle-001"), or
// the .neo header's name. snprintf style, as v1.3's disc_id.
size_t   fb_durian_title(const FbCore* core, char* out, size_t cap);

// v1.4. The game's identity: the set name ("mslug"), or for a .neo "neo-" and its NGH number
// in hex ("neo-0999"). snprintf style. Stable across runs: apps key saves and states on it.
size_t   fb_durian_game_id(const FbCore* core, char* out, size_t cap);
```

- Durian's zip reader (stored and deflate only; `miniz_oxide`, MIT/Apache-2.0, no `zip` crate)
  lives in durian-ffi. durian-core stays dependency-free (ROM-FORMAT.md).
- The core inflates each chip straight into its final buffer, so the peak is the cart plus one
  chip's compressed bytes, never the whole zip in memory.
- **Telling a Neo Geo zip from another fruit's** (an app's library, like the launcher's open
  question in ROM-FORMAT.md): a zip whose members include a P-ROM chip name
  (`*.p1`, `*.sp2`, `*.ep1`, `*-p1.*`) is a Neo Geo set. Skip `neogeo.zip`.
- **Cart budget for mobile: 96 MB.** Every unencrypted commercial cart fits (the largest exit
  title, KOF '96, is about 45 MB). Over 96 MB is `FB_ERR_ROM`. The core's own use is about 2 MB
  plus states.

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

## Decisions to make

1. **Default machine in the apps:** MVS, USA, as the desktop (recommended; the coin-up and
   attract mode are the Neo Geo most people know), or AES (START starts, no Coin button).
2. **Free play by default on mobile?** Recommended: no, keep the backup RAM's defaults, and let
   the apps offer it in the game's settings.
3. **A zip set through `FbFile`** (recommended: nothing has to fit in memory twice, and it covers
   clones), rather than the app passing one zip's bytes to `create`.

## Tests durian-ffi ships (`durian-ffi/tests/abi.rs`)

- NULL safety on every call; garbage `.neo` and garbage files (`FB_ERR_ROM`).
- `info` and `display` as in the table; `abi_version` 1 and `abi_minor` 4.
- The frame: 304 x 224, A = 255, not one colour after hello draws.
- 48 kHz within 2%; the state round trip; another game's state and garbage (`FB_ERR_STATE`).
- The save: 67584 bytes only, the dirty flag, kept across a state load (the card) and a reset.
- Buttons by position, reaching the board's inputs (COIN on L, SERVICE on L3).
- `set_machine` before and after the first frame.
- `set_cab` reaching the backup RAM, and `set_rtc` reaching READ_CALENDAR (Durian's `rtc` test
  program).
- `create_files` from in-memory callbacks:
  - a zip set built in the test from Durian's own `hello` chips, stored and deflated;
  - a clone with its parent;
  - a missing chip, a CRC mismatch, a protected set and the BIOS set's names (`FB_ERR_ROM`);
  - no read after the call returns.

With `DURIAN_ROMS` set, the six exit sets also go through `create_files`.

## The golden (for approval at M6)

Durian's own `tests/roms/bin/hello.neo` (MIT; shipped as the release asset `durian-hello.neo`)
goes through `fb_durian_create` with the defaults (MVS, USA), then 60 `run_frame` calls with no
input. The golden is the FNV-1a 64 (offset basis cbf29ce484222325, prime 100000001b3) of the
304 x 224 x 4 framebuffer bytes. The value goes with a PNG of the frame
for review.

## History

- 2026-10-12: draft (M6), sent for review.
