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
| hello | the boot through the HLE BIOS (USER command 2), the fix layer, VBlank. The app golden | loads (M0); boots at M1 |

## CPU suites

| Suite | Result |
|---|---|
| SingleStepTests/z80 (1604 files) | 1,604,000 / 1,604,000 (Cherry's Z80, copied at cf478f3). The per-T-state bus pins are not compared: the Z80 ticks whole bus cycles |
| zexdoc, zexall | all 67 groups OK |
| SingleStepTests/680x0 (68000) | pending: Plum's 68000 |

## Public test programs and homebrew

None yet. Each is licence-checked and recorded in CLEAN-ROOM before `scripts/fetch-tests.*`
fetches it.

## Exit titles (`DURIAN_ROMS`, RomM's MAME-style sets)

| Title | Set | Loads (M0) | Notes |
|---|---|---|---|
| Metal Slug | mslug | yes: NGH 0201, P 2 MB (P1 halves swapped) | |
| Samurai Shodown II | samsho2 | yes: NGH 0063, P 2 MB | |
| The King of Fighters '96 | kof96 | yes: NGH 0214, P 3 MB | |
| Blazing Star | blazstar | yes: NGH 0239, P 3 MB | |
| Puzzle Bobble | pbobblen | yes: NGH 0083, P 512 KB | |
| Top Hunter | tophuntr | yes: NGH 0046, P 2 MB | |

## Choices where the documentation is open

- **Colour output.** Component = (5-bit value << 1) | NOT dark bit (the wiki's colour
  converter), expanded to 8 bits as (v << 2) | (v >> 4).
- **The L0 zoom table.** Pending: see PROGRESS "Open threads".
