# Durian compatibility

Every test program and commercial title Durian runs, with its result. CI runs the suite on every
push (`cargo test --workspace`, `DURIAN_TESTS_REQUIRED=1`); the commercial titles run locally
from `DURIAN_ROMS`.

## Durian's own test programs (`tests/roms`, MIT)

Built by `scripts/build-test-roms.ps1` (Docker, Ubuntu 24.04, ngdevkit's compilers, Durian's own
crt0 and M1) into `tests/roms/bin/*.neo`, committed with a MANIFEST that `own_roms_are_current`
checks. Self-checking: each writes "ok - " / "FAIL - " lines and a "<name>: N/M passed" summary to
the log block at $10E000 ("DLOG", a u16 big-endian length, text) and to the fix layer.

| Program | What it checks | Status |
|---|---|---|
| hello | the boot through the HLE BIOS (USER command 0, SYSTEM_RETURN, command 2), the fix layer, VBlank. The app golden | **passes** (M1): 2/2 on MVS and AES, the text on the fix layer, its VBlank counter running (`durian-test/tests/boot.rs`) |
| lspc | the VRAM ports and modulo, the raster counter, VBlank's line, auto-animation, the timer IRQ (every 16 lines, repeating). Its screen: flips, a sticky chain with a half-width link, horizontal shrink 0-F, vertical shrink $FF-$1F, the 4- and 8-tile auto-animation, dark-bit swatches. Tiles from `scripts/make-lspc-tiles.py` | **passes** (M2): 6/6 (`own_roms.rs`); screen pinned in `tests/golden.toml` |
| card | the memory card through the system ROM: CARD search (1), load (2) of its own save (NGH 0997, sub 0, a "DURIANCD" magic and a boot count), save (3), and CARD_ERROR formatting a blank card | **passes** (M3): boot counts 0, 1, 2 across reboots from the save file, on AES and MVS (`states.rs`, `a_memory_card_save_survives_a_reboot`) |
| rtc | the MVS calendar: READ_CALENDAR reads the test date and counts seconds, SETUP_CALENDAR sets it across a year end; the raw uPD4990A lines (REG_RTCCTRL, REG_STATUS_A bits 6-7) read the time, set it and show the time pulse | **passes** (M5): 6/6 on MVS (`own_roms.rs`) |
| dips | soft DIPs: its header describes a time, a count, choices and a page break; it logs BIOS_GAME_DIP. MVS: the defaults, then values edited in the backup RAM after a reboot, an out-of-range value as its default; AES: the defaults | **passes** (M5): `own_roms.rs` `dips_get_their_soft_dips`; the frontend's `a_soft_dip_edit_reaches_the_next_power_on` |
| cardui | the system ROM's memory card screens: a load with no data (the message), a save on a blank card (formatted: silently on MVS, after a question on AES), a save too big for the card (the full-card menu) | **passes** (M5): `own_roms.rs` `the_card_screens_answer_as_the_player_chooses` (MVS delete and cancel, AES format and no, write-protected); screens in `tests/golden.toml` (`cardui-aes`) |
| howto | HOW_TO_PLAY: a command list at $10F300 (8x16 text lines through MESS_OUT, the arrows and button A blinking in loops, all four buttons) runs as a system ROM screen and returns after its 166 frames of waits | **passes** (M5): 1/1 (`own_roms.rs` `how_to_play_runs_its_list_and_returns`); screens in `tests/golden.toml` (`howto`) |
| timer | the timer IRQ at its pixel: a frame-start reload of 106 lines + 40 pixels interrupts in line $152 (the wiki's Neo Turf Masters timing), then a repeat of 768 pixels every two lines | **passes** (M7): 2/2 (`own_roms.rs` `timer_interrupts_at_its_pixel`); a line-at-a-time timer fails it |
| raster | the LSPC's pipeline: a write early in active line 100 moves a full-height bar (shows from line 101) and makes a new one visible (shows from line 102). Its tiles are a copy of lspc's | **passes** (M7): `own_roms.rs` `sprites_follow_the_lspc_pipeline` reads the picture; drawing a line whole at its end fails it |

## CPU suites

| Suite | Result |
|---|---|
| SingleStepTests/z80 (1604 files) | 1,604,000 / 1,604,000 (Cherry's Z80, copied at cf478f3). The per-T-state bus pins are not compared: the Z80 ticks whole bus cycles |
| zexdoc, zexall | all 67 groups OK |
| SingleStepTests/m68000 (127 files) | 317,500 / 317,500 with `DURIAN_SST_FULL=1`, bus transactions included (Plum's 68000, copied at b83bf89); CI runs the first 1000 of each file |

## Public test programs and homebrew

None yet. Each is licence-checked and recorded in CLEAN-ROOM before `scripts/fetch-tests.*`
fetches it.

## Exit titles (`DURIAN_ROMS`, RomM's MAME-style sets)

**How the launcher sees a set.** `scripts/site-data.py` writes each title's set name ("mslug")
as its serial in compat.txt, lowercase, as in game_id. The launcher compares serials
case-insensitively and falls back to the title for an unknown code. From launcher v1.4.0, a
Neo Geo `.zip`'s code is its file stem, and the launcher claims the zip for Durian by its
members (ROM-FORMAT "The launcher's mapping"). That code is used **only for compat
matching**: a renamed zip shows no compat status in the launcher, but it still plays. Durian
identifies the set, and finds a clone's parent among the zips beside it, by CRC (e42f377, as
CORE-ABI v1.4's `create_files`), so renamed sets and renamed parents both load. That is
acceptable on desktop, where nothing renames MAME sets.

**Status (M8).** "Plays (scripted)" means the title reaches play on MVS and AES under an input
script and every pinned golden matches (`tests/golden.toml`, reviewed). It
becomes "Plays" when it passes the hand-play, which is owed after the v1.0 release. No exit title has a known
failure; the machine-wide gaps are under "What Durian does not model". Speed is
`scripts/bench-m8.sh` under `--profile dist`, the better of two runs; the gate is p99 <= 16.7 ms
and fps >= 59.19. **The A18 Pro gate passed** on ab99dbd, 6 of 6, every hash matching (the
A18 column); the Desktop column is the development PC.

| Title | Set | Status | Verified (goldens) | A18 Pro (p99, fps) | Desktop (p99) | Notes |
|---|---|---|---|---|---|---|
| Metal Slug | mslug | Plays (scripted) | the attract loop (550, 900); a coin-up on MVS and the AES start to Mission 1 in play (1400, 2400, 3000) | 1.33 ms, 963 | 16.8x (1.23 ms) | NGH 0201, P 2 MB (P1 halves swapped). On MVS: COIN, CREDIT 01, START; on AES: START, then A at the menu. Calls CARD load (2) at game start. The grey crack through the logo is the impact crater's art: the logo lands over it (frame 550 shows the crater alone); 38 sprites on that line, the background sprite showing through the logo tiles' own transparent pixels |
| Samurai Shodown II | samsho2 | Plays (scripted) | the intro text scroll (600, 900); the first fight on MVS and AES (2200, 3000) | 1.28 ms, 973 | 16.8x (1.29 ms) | NGH 0063, P 2 MB. Frame 1500 of a coin-up is the intro's red flash, so it is not pinned. Reads the calendar on MVS. Calls CARD load (2) at game start |
| The King of Fighters '96 | kof96 | Plays (scripted) | member select (MVS) / order select (AES), then the fight (1500, 2200, 3000) | 1.30 ms, 1004 | 17.7x (1.29 ms) | NGH 0214, P 3 MB. One watchdog reset on an MVS's first boot: its security check (HLE BIOS, Watchdog). Calls CARD load (2) at game start. Its "SAVE RECORD?" task ($1F16, entered from $54642, $58A3C, $6218A) checks the card-detect bits and compares against a record, so it most likely saves on a new high score. Scripted play never gets there; Blazing Star's card save covers the path |
| Blazing Star | blazstar | Plays (scripted) | stage 1's title, then the stage (1500, 2200, 3000); the card save at the game over and its load on the next boot (`card_saves.rs`, MVS and AES) | 1.22 ms, 1038 | 18.9x (1.15 ms) | NGH 0239, P 3 MB. One watchdog reset on an MVS's first boot: its security check. "iNSERT COIN(S)" is the game's own font: ASCII tile codes in palette 6 from the cart's 256 KB S ROM. Reads the calendar on MVS. Calls CARD search (1), save (3) and CARD_ERROR |
| Puzzle Bobble | pbobblen | Plays (scripted) | the title (300, 900); round 1, then the continue screen after the script loses (1400, 1700) | 1.08 ms, 1192 | 21.5x (1.12 ms) | NGH 0083, P 512 KB. Calls CARD search (1) |
| Top Hunter | tophuntr | Plays (scripted) | the first stage on MVS and AES (1500, 2200, 3000) | 1.29 ms, 949 | 16.4x (1.32 ms) | NGH 0046, P 2 MB. Calls CARD load (2) at game start. Its second bench run had a 12.9 ms worst frame (p99 2.31 ms), but the first run's 1.97 ms worst points to a host hiccup, not the game |

### The BIOS calls each title makes (M5)

Recorded with `--trace-bios` over a coin-up run of 5400 frames per title on MVS. Every call these titles make is implemented; none falls through to an unhandled entry.

| Call | mslug | samsho2 | kof96 | blazstar | pbobblen | tophuntr |
|---|:-:|:-:|:-:|:-:|:-:|:-:|
| BOOT, SYSTEM_INT1, SYSTEM_IO, SYSTEM_RETURN | yes | yes | yes | yes | yes | yes |
| CREDIT_CHECK | yes | yes | yes | yes | yes | yes |
| MESS_OUT, FIX_CLEAR | yes | | | | | yes |
| LSP_1ST | | yes | yes | yes | | |
| READ_CALENDAR (MVS) | | yes | | yes | | |
| CARD load (2) | yes | yes | yes | | | yes |
| CARD search (1) | | | | yes | yes | |
| CARD save (3), CARD_ERROR | | | | yes | | |

No exit title calls HOW_TO_PLAY, SETUP_CALENDAR, CONTROLLER_SETUP or CREDIT_DOWN in these
runs. Each of those has its own test program or unit test (`tests/roms/howto`, `rtc`, the
`bios::calls` tests).

## Carts Durian refuses (M7 report: protection and encryption)

From the set database (MAME's CC0 software list, 307 sets with clones and bootlegs; Durian's own
two test sets left out). `SetEntry::unsupported` refuses a set by its slot feature, by an
`audiocrypt`/`mcu` area or by a chip layout it does not handle (`load32_*`), with a message naming the hardware. Nothing is guessed: a refused set
never runs half-decrypted.

| Kind | Sets | Parents (examples) | What it is |
|---|---:|---|---|
| none (plain) | 212 | the six exit titles, nam1975 ... | plain carts: Durian runs them |
| `boot_*` | 28 | sbp, and bootlegs of others | bootleg boards' own scrambling |
| `cmc42_*` | 10 | zupapa, ganryu, s1945p, preisle2, bangbead, nitd, sengoku3 | NEO-CMC42: the C and S ROMs encrypted |
| `cmc50_*` | 5 | kof2001, jockeygp | NEO-CMC50: as CMC42, plus an encrypted M1 |
| `sma_*` | 10 | kof99, garou, mslug3, kof2000 | NEO-SMA: the P ROM scrambled, a protection device and a random-number port |
| `pcm2_*` | 7 | mslug4, rotd, pnyaa | NEO-PCM2: the V ROMs encrypted |
| `k2k2_*` | 10 | kof2002, matrim, samsho5, samsh5sp | the KOF 2002 family: CMC50 and PCM2 together, with a P scramble |
| `pvc_*` | 5 | mslug5, svc, kof2003 | NEO-PVC: P banking and protection, plus CMC50 and PCM2 |
| `rom_*` | 7 | fatfury2, ssideki, kof98, mslugx | a protection device on an otherwise plain cart (KOF '98's PROGSF1 board unscrambles and overlays the P1 ROM through a CPLD: the wiki's KOF '98 page) |
| `mcu` area | 4 | ridhero, lbowling, trally | a protection microcontroller |
| `load32_byte` chips | 9 | alpham2p, burningfp, gpilotsp, kotm2p, lresortp, stakwindev, viewpoinp | prototype boards whose C chips interleave four ways (32-bit), a layout the assembler does not handle |

**95 of 307 sets are refused, by design, until after v1.0.** The wiki has pages for NEO-CMC,
NEO-SMA, NEO-PVC and NEO-PCM2 ("Copy protection" links them), so the documentation is there.
They are post-v1.0 because each is a decryption or protection model of its own, and the plan
puts them there. A `.neo` made by NeoBuilder stores a CMC or PCM2 cart already decrypted
(ROM-FORMAT.md), so those could run through the plain path. SMA and PVC carts bank the P ROM's
second megabyte and add protection reads, so they need their chip modelled even when decrypted.
The wiki's SMA and PVC pages say they come from MAME's device sources (CLEAN-ROOM,
Exposures), so whether they may be used is a question for before that work.

## What Durian does not model (M7: accuracy)

Every exit title reaches its checkpoints on MVS and AES (`tests/golden.toml`), and none shows
a failure we know of. These are the known differences from the hardware, each with its cause.
None is visible in the exit titles' pinned frames.

| What | Durian | Why |
|---|---|---|
| Sprite height 33 | draws the 512-line window, like 32 | the wiki gives one sentence ("loops borders when shrinking") and an example picture, not a rule |
| The parse's sprite #0 fill | sprite 0 is an ordinary sprite | the wiki's parsing section is a draft (LSPC, above) |
| Timing inside a line | a line's parse, draw and output happen at its end; the fix layer and the palettes are read once a line | the wiki gives the access slots, not when within a line a 68000 write lands relative to them. So a write mid-line shows on the whole line, or from the next line (sprites), not from its pixel. Raster effects work a line at a time, as Neo Turf Masters' 2-line timer steps need |
| The raster counter inside a line | it changes at a Durian line's start (the start of horizontal blanking) | the wiki gives each line's counter value, not the pixel at which it changes |
| 68000 access to VRAM | every write lands at once | SNK's rule is at most one write per 12 68000 clocks (the wiki, "Rendering logic"); faster writes are the game's bug on hardware and are not reproduced |
| The AES's clock | both systems run on the MVS's 24 MHz: 59.1856 frames a second | the wiki's "Framerate" page gives an AES 24.167829 MHz (59.599 Hz NTSC), 0.7% faster, sound included. CORE-ABI v1.4 froze one frame rate for both (15625/264). Ruling (2026-10-12): left for v1.0, so an AES game runs about 0.7% slow, pitch included. An exact AES clock is on the post-v1.0 list; whether desktop-only or by an ABI v1.5 is decided then |
| PAL (312 lines, 50.43 Hz) and REG_TIMERSTOP | 264 lines for every region; REG_TIMERSTOP is ignored | the MVS is 264 lines in every region; only a European AES is PAL, and its timing is not implemented before v1.0 |
| REG_SHADOW | halves each colour component | the DAC's real drop is not documented (LSPC, above) |
| Protected and encrypted carts | refused | "Carts Durian refuses", above |

## Choices where the documentation is open

- **Colour output.** Component = (5-bit value << 1) | NOT dark bit (the wiki's colour
  converter), expanded to 8 bits as (v << 2) | (v >> 4).
  So the dark bit is the shared lowest bit of all three components: one DAC step (4 of 255),
  zero components included. The lspc swatches pin it. Grey $0888 / $8888 = (134,134,134) /
  (130,130,130); red $4F00 / $CF00 = (255,4,4) / (251,0,0) (`lspc_passes_its_checks`). On
  screen the checkerboard halves are close to indistinguishable, as on hardware.
- **The L0 zoom table: derived.** `reverse8(s ^ $88) <= z` (CLEAN-ROOM "Derived: the L0 rule").
  It matches the wiki's example and the published CRC of the LO dump. The check on screen is the
  M2 Samurai Shodown II shots.

## LSPC (choices the wiki leaves open)

- **Sprite Y.** The wiki says "the actual position is 496-Y, from the top border". Durian counts
  sprite lines from the top border, 16 lines above the first active line (the fix map's row 2).
  The wiki's sprite tutorial reads as if Y counted from the first active line instead, so the
  M2 attract screens (sprites against fix text) are the check.
- **Sprite pixel order.** The wiki says each 8-pixel row is "stored backwards"; its decode
  pseudocode reads bit 7 - x. Durian takes the leftmost pixel from bit 0 ("backwards"), which
  matches the fix layer's low-nibble-first order. To be checked on the M2 shots.
- **The sticky bit** places a sprite at the previous sprite's X plus its shrunk width
  (horizontal shrink + 1).
- **The 381 sprites** are VRAM entries 0-380. The 96-per-line limit counts sprites whose window
  covers the line, in VRAM order.
- **Height 33 and up** draws the whole 512-line window, like 32. The "loops borders when
  shrinking" behaviour of 33 is not modelled yet.
- **REG_SHADOW** halves each component; the DAC's real drop is not documented.
- **VBlank** is raised at the bottom border's first line (counter $1F0). The frame-start timer
  reload (REG_LSPCMODE bit 6) and the auto-animation tick happen there too. A Durian line starts
  at the beginning of its horizontal blanking, where the wiki puts the frame-start reload.
- **The timer counts pixels on the 68000's clock (M7).** One pixel is 2 cycles at 12 MHz. Each
  reload sets the clock at which the counter reaches 0 (value + 1 pixels later), and the machine
  checks it before every instruction, so IRQ2 comes at its pixel, mid-line. A repeat reloads from
  the expiry, not from the acknowledge. Until M7 the timer ran a line at a time, so every IRQ came
  up to a line late. Gate: `tests/roms/timer`, the wiki's Neo Turf Masters timing moved 40 pixels
  into its line, with IRQs in line $152 and then every two lines; the old model gives $153 and
  fails it. No pinned screen changed.
- **The LSPC's pipeline (M7, wiki "Rendering logic").** At the end of each line Durian:
  1. shows that line: its line buffer, with the fix layer drawn from the fix map as it is now
     (the wiki draws fix pixels in real time) and the palettes as they are now;
  2. draws the next line's sprites into the other line buffer, from their attributes now;
  3. parses the line after that: which sprites cover it, at most 96, in VRAM order.

  So a sprite moved mid-frame shows one line later than it was written, and a sprite that
  newly covers a line shows two lines later. The wiki marks the parsing part of the page "a
  draft"; the line buffers and the real-time fix layer are firm. A sprite moved between its
  parse and its draw is drawn where it is now, at the row the line falls on. Until M7 a line was
  drawn whole at its end. Gate: `tests/roms/raster`, a write in active line 100 that moves a bar
  (shows from 101) and shows a new one (from 102); the old model fails it. No pinned screen
  changed: the exit titles' pinned frames move no sprite mid-frame.
- **Not modelled from the draft:** the parse filling an unfull list with sprite #0 (so sprite 0
  is drawn again and again; the wiki gives that as why sprite 0 is not used). Durian treats
  sprite 0 like any other. The parse's own timing inside its line (381 reads, 96 writes, the
  slots) is not modelled either: a list is made at the end of the line.

## YM2610 (choices the documents leave open)

- **FM** is Plum's OPN core (CLEAN-ROOM), one sample per 55.5 kHz tick. The YM2610 has four
  channels, 2, 3, 5 and 6, which are the core's 1, 2, 4 and 5. Key-on codes 0 and 4 (channels 1
  and 4) key nothing. Register 27h bits 6-7 set channel 3's special mode; the YM2610 has no CSM.
  The 9-bit channel outputs are summed by pan into the mix (the weights are under **Levels**).
  Plum's known approximations (SSG-EG edge cases, the PM shape, same-sample operator chaining)
  are M7's.
- **ADPCM-A** decodes with the Dialogic/OKI algorithm: diff = step/8 + step (bit 2) + step/2
  (bit 1) + step/4 (bit 0), the 12-bit accumulator clamped to -2048..2047, the index
  -1/-1/-1/-1/2/5/7/9, clamped to 0..48. It is decoded on every third 55.5 kHz tick (18.5 kHz).
  Addresses advance within a 1 MiB page. The end flag is raised after the last code of the end
  block unless it is masked ($1C).
- **ADPCM-B** uses the datasheet's decoder. Delta-N / 65536 codes per 55.5 kHz tick, linear
  interpolation between the last two samples, and volume $1B is linear (/256).
- **Levels.** ADPCM-A attenuation is 0.75 dB steps (total level + channel level). The SSG uses
  32 levels 1.5 dB apart; a fixed volume v plays as envelope step 2v + 1.
- **The mix (`ym2610.rs` `mix`): the v1.0 weights.** The M4 listening pass (2026-10-12) on
  FLACs of Metal Slug, KOF '96 v2 and Blazing Star: "All of the audio files sounded good". Every source
  gets the same full scale per channel, +-8192:
  - ADPCM-A's channels and ADPCM-B come out of `adpcm.rs` at +-32768, so they get 1/4;
  - the FM's channels are 9-bit (+-256), so they get x32;
  - the SSG (mono, analog on the board) keeps its old weight of 1/4 of ADPCM's, so it gets 1/8.

  Then a master gain of 3/4. The M3 mix (ADPCM at full scale per channel, and FM x8) clipped
  17,546 samples of ADPCM-A alone in Metal Slug's first mission.
- **Measured peaks with this mix** (`durian-test --wav`, the first 2 s skipped):

  | Run | Peak | dBFS | p99.9 | RMS |
  |---|---|---|---|---|
  | Metal Slug, MVS coin-up play (3000 frames, `tests/inputs`) | 20,483 | -4.1 | 12,751 | 3,150 |
  | Metal Slug, AES start play (3000 frames) | 21,587 | -3.6 | 13,034 | 3,238 |
  | KOF '96, attract (2400 frames) | 15,729 | -6.4 | 10,309 | 2,745 |
  | KOF '96, coin-up play (5400 frames) | 15,398 | -6.6 | 10,014 | 2,616 |
  | Blazing Star, attract (2400 frames) | 5,957 | -14.8 | 4,713 | 1,098 |
  | Blazing Star, coin-up play (5400 frames) | 8,462 | -11.8 | 5,021 | 1,194 |
  | Top Hunter, attract (2400 frames) | 19,907 | -4.3 | 12,420 | 3,629 |
  | Samurai Shodown II, attract (2400 frames) | 9,844 | -10.4 | 6,383 | 1,011 |
  | Puzzle Bobble, attract (2400 frames) | 11,057 | -9.4 | 6,156 | 838 |

  No run clips. Blazing Star is quiet because its music is ADPCM-B alone (no FM, no SSG), with
  ADPCM-A for the effects; its in-game levels are its own. KOF '96's and Blazing Star's attract
  sound is all ADPCM.
- **The SSG** runs at 500 kHz (8 MHz / 16): tones at 250000 / period, noise at half that rate
  (17-bit LFSR, taps 0 and 3), and the envelope at 32 steps a period.
- **Timers.** A takes 144 x (1024 - TA) master clocks and B takes 2304 x (256 - TB). A flag sets
  only when its IRQ is enabled; /IRQ = either flag. The busy bit always reads 0.
- **Resampling.** Every 55.5 kHz tick is box-averaged into the 44.1 kHz frame it falls in.

## HLE BIOS (choices; docs/HLE-BIOS.md)

- **The eye-catcher is skipped.** A header $114 of 0 asks the system ROM to draw the NEO-GEO
  logo; Durian has no logo animation and goes straight to the demo. AES command 1 (the game's
  own logo) is not issued yet.
- **SR on USER calls.** Every command starts at $2700 (interrupts off), and the game enables them
  when its init is done. The wiki says so for command 0; for commands 2 and 3 testing settles it:
  a game's DEMO_END may clear work RAM on a coin, and its title rebuild a palette queue before
  enabling interrupts. Entered at $2000 (the M1-M3 choice), VBlank ran the empty queue through
  RAM and the watchdog reset the machine at every coin-up (`watchdog.rs`). The stack is reset to
  $10F300 for each.
- **SM1 is not emulated.** The cart's M1 runs from power-on; the boot sends the Z80 no command
  (no slot switch on a one-slot board). The Z80 bank windows start on the linear mapping.
- **Coins.** With one coin chute (hard DIP 2 off, the default), every coin feeds player 1's
  counter ($D00034), and both players start from it. Free play is hard DIP 7.
- **Leaving the demo.** A coin during command 2 calls COIN_SOUND, then DEMO_END. When DEMO_END
  returns, the BIOS leaves the demo itself (SYSTEM_RETURN's path): command 3 if there are
  credits, else command 2 again. Checked against the exit titles at M3/M5.
- **Watchdog.** More than 8 frames without a kick resets the machine (the wiki's ~8 frames).
  KOF '96 and Blazing Star rely on it as a security check (wiki "Watchdog", "As a security
  measure"). On an MVS's first boot, their command 0 writes the backup RAM and then waits with
  interrupts off (about 18 frames), so they reset
  exactly once. A boot from that backup RAM never resets (`watchdog.rs`). AES has no backup RAM
  and skips it.
- **68000 wait states.** ROMWAIT/PWAIT are 0; the memory card adds 2 per access.
- **Raster timer.** It runs a line at a time (384 pixels); sub-line timing is M7.
- **The AES start.** On AES, START during command 2 or 3 calls PLAYER_START with the start
  flags alone: no credits are needed or counted. Coins are counted on MVS only.

## Memory card (the HLE CARD and CARD_ERROR calls; `bios/card.rs`)

- **The 2 KiB card's layout.** Durian picked a layout of 32 blocks of 64 bytes. Block 0 is the
  header. Blocks 1-2 are the directory (32 entries). Block 3 is FAT1, block 4 is FAT2 (a copy),
  and blocks 5-31 are data. Games only see the card through the system ROM's calls, so the
  layout only has to stay stable between Durian sessions. A card written by real hardware is
  not expected to read.
- **The header.** "NEO-GEO" plus $80, in every other byte from $20; the CARD_SIZE word $1000; the
  region byte at $30. A FAT's checksum is the wrapping sum of its 32 bytes; a mismatch answers
  $83 (FAT error).
- **BIOS_CARD_SUB.** The sub number is the byte at $10FDD0 (the wiki: "byte or word"). A game may
  byte-write it, or load straight after a search and leave the search's mask word
  in place: $0001 means "sub 0 exists", and the byte, 0, is the sub it loads. The M3 rule (the
  high byte if non-zero, else the low byte) read that as sub 1 and answered $82
  (`card_saves.rs` fails on it).
- **CARD_ERROR follows the wiki's SP-S2 table** (`ui.rs`, docs/HLE-BIOS.md "BIOS screens"):
  - a load or user-name load with no data or a write-protected card: "NO DATA FOR THIS GAME.";
  - a load on a broken FAT: "ERROR ON MEMORY CARD.";
  - a save on an unformatted card or a broken FAT, or a user-name save on an unformatted card:
    format and run it again, silently on an MVS; an AES asks ("FORMAT IT?", the cursor starting
    on NO, LEFT/RIGHT and A; B is NO);
  - a full card on a save: a menu of the card's saves (NGH-sub and data title). A deletes the
    save under the cursor and retries the save; CANCEL or B gives up ($84 stays);
  - a write-protected save, delete or user-name save: "MEMORY CARD WRITE PROTECTED.";
  - anything else: nothing.

  Messages close with A, B or START, or after 3 s. Buttons count only after 10 frames, so a
  press still held from the game does not answer. The wiki gives no layout, so these screens
  are Durian's own: Durian's opaque font in a box on the fix layer, fix palettes 14-15, in
  Durian's chrome colours (docs/branding: Cream on Night, the highlight in Night seed).
- **The fix layer is the system ROM's while a screen shows.** REG_BRDFIX switches the whole fix
  layer to the SFIX, so the game's fix text disappears until the screen closes. Its fix map,
  the two palettes and the switch are restored exactly.
- **The card is removable media.** Save states never include it, so a state load never rolls
  it back. The save file holds the card (2 KiB) and then the backup RAM (64 KiB).
- **Commercial saves.** Blazing Star saves its 24-byte block (its title, then 4 bytes of its own)
  at the game over: a blank card is formatted through CARD_ERROR. Its next boot, from the save
  file, loads it ($00) and does not save again, on MVS and AES. `card_saves.rs` changes the
  block's last 4 bytes on the card between sessions to prove the load reads the card. Metal Slug,
  KOF '96, Samurai Shodown II and Top Hunter load at game start, and Puzzle Bobble searches.
  KOF '96 played to a game over saves nothing (on MVS its records go to the backup RAM; on AES a
  low score sets no record).

## The calendar (`rtc.rs`, the MVS's uPD4990A)

- **It runs on emulated time** (12 MHz 68000 cycles), so a run is deterministic. The window sets
  it to the host's local time at every power-on, as a battery-kept board clock would read.
  Headless runs, the bench and the tests keep the fixed date, Monday 2026-10-12 12:00:00.
- **The serial chain** is 52 bits: the 4-bit command register feeds the 48-bit time register,
  whose bit 0 is DATA OUT. The time register shifts only in register-shift mode, so a time set is
  48 data bits followed by command 2's bits. The month is binary in the chip, BCD in BIOS RAM.
  Every year divisible by 4 is a leap year (a two-digit year).
- **The time pulse** is 64 Hz at power-on (commands 4-7: 64/256/2048/4096 Hz; 8-B: every 1, 10,
  30 or 60 s, a 50% square). Test mode (F) is ignored. **An AES has no RTC:** REG_STATUS_A bits
  6-7 read 0.

## Soft DIPs (`bios/softdip.rs`)

- **Stored per game in backup RAM.** On an MVS they sit at $D00220 (the wiki's "Games soft DIPs
  settings", 16 bytes a slot; Durian's game is slot 0). The game's first boot (USER command 0)
  writes the defaults. Each boot copies them to BIOS_GAME_DIP. **An AES always plays the
  defaults** (the wiki).
- **Out-of-range values read as the default.** The wiki asks whether the system ROM checks the
  bounds; Durian does, so a corrupt save file cannot hand a game a value it does not offer.
- **Page breaks.** A simple entry of zero choices with a used entry after it is a page break
  (one string, no value). Trailing zero entries are unused.
- **The settings menu** is the frontend's Settings › This game. Edits apply from the next
  power-on, as after an MVS settings menu. Times step by 15 s up to 29:59; counts run 1-99, and
  0 ("WITHOUT") to 100 ("INFINITE").

## The arcade cabinet (Settings › System; `bios::calls::Cab`)

- **What an operator sets on an MVS**, kept where the system ROM keeps it:
  - free play is hard DIP 7 (`dips` bit 6 low);
  - the coinage of each chute is in backup RAM at $D0003A-$D0003D: coins needed, then credits
    added, for chute 1 and then chute 2;
  - the demo sound is SOUND_STOP at $D00046. Games read it themselves (wiki "Backup RAM": "no
    sound at all if non-zero, except coinage sound effect").
- **The defaults are the backup RAM's own:** chute 1 is 1 coin for 1 credit, chute 2 is 1 coin
  for 2 credits, and the demo has sound.
- **They apply at every power-on** (`NeoGeo::reset`). The settings live in the frontend's
  settings file and are written into the game's backup RAM before the boot reads it. If that RAM
  is blank, it is initialised first, so the boot keeps them. A save file from before, with other
  values, takes the frontend's at its next power-on. An AES has no backup RAM; only the DIP is
  set.
- **Coinage choices** are 1 coin for 1 to 4 credits, or 2 to 5 coins for 1 credit. Values are
  1-9. A hand-written file may hold any pair in range, and it shows with nothing selected.
- **Gates:** the `bios::calls` test `the_cab_settings` (coinage arithmetic, free play, the AES)
  and own_roms `the_cab_settings_apply_at_power_on` (through a boot and a blank save file).

## HOW_TO_PLAY (`bios/howto.rs`)

- **The screen** is the wiki's tilemap (38 x 14 blocks of 8x16, each a page-7 tile over its
  page-8 twin; the edge is tile $7FF; the text box holds the 8x16 font's spaces, $9920/$9A20)
  with Durian's own art (`scripts/make-howto-tiles.py`, SFIX pages 7-8): a panel, a joystick ring
  with eight arrows, the A-D buttons in the Neo Geo arc, a header bar and a text box, in Durian's
  colours. The wiki gives no art. The palettes follow its roles: the joystick 0 (arrows in
  colours 5-12, Up then anticlockwise), the buttons $A dim and $B lit, the frames $C, the rest
  $D; text palette 9.
- **The header bar is the game's to fill.** The tilemap repeats one tile ($05 over $09) along
  it, so the screen cannot carry fixed text there: a title (the wiki's NAM-1975 example writes
  "NAM 1975") comes from the game's own MESS_OUT lines, written over those tiles like the text
  box's. Durian's `howto` test writes only text-box lines, so its bar shows empty.
- **The 8x16 font** for the text lines is Durian's 8x8 font at double height in SFIX pages 9
  (upper halves) and $A (lower halves).
- **The command list**: type 0 sets the loop counter (the loop starts after it), and $FF counts
  down and loops back. Types 1 and 2 light the arrows and the buttons; a null longword after
  them, then a word, is a wait. Any longword above $FFFF is a MESS_OUT list, then a word wait. A
  null longword where a command is due ends it. The format is ambiguous where a list ends right
  after a type 1 or 2 command: Durian reads that null longword as a wait, and its word (usually
  0) as the frames, then reads on.
- **It returns when the list ends**, or after 60 s (a list that never ends). It is a system ROM
  screen like CARD_ERROR's (docs/HLE-BIOS.md "BIOS screens"), and the game's fix layer, palettes
  and backdrop are restored afterwards. No exit title calls it (the M5 inventory); the wiki names
  NAM-1975 and Baseball Stars Professional.
