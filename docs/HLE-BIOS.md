# Durian's HLE BIOS

Durian needs no BIOS file. The system ROM window ($C00000-$C1FFFF) holds an image Durian builds
at power-on (`durian-core/src/bios/`), and Rust carries out what the system ROM does. Sources:
the NeoGeo Development Wiki's pages on the BIOS calls, the RAM locations, backup RAM, boot,
memory card, soft DIPs, the USER/PLAYER_START/DEMO_END/COIN_SOUND protocol and MESS_OUT. No
BIOS dump or disassembly is used (CLEAN-ROOM).

## Mechanism: trampolines the 68000 really executes

Every documented entry point ($C00402 boot, $C00438 SYSTEM_INT1, $C00444 SYSTEM_RETURN,
$C0044A SYSTEM_IO ... $C004D4 CONTROLLER_SETUP) holds two real instructions: `NOP` followed by
`RTS` (or `RTE` for interrupt entries). Each sits in its documented 6-byte slot, padded with
`NOP`.

1. Before every instruction, the system checks whether the 68000 is about to execute a
   trampoline's `NOP` (`instruction_pc()` in the trampoline table). If it is, the HLE runs that
   call in Rust against the machine (RAM, VRAM, palettes, I/O, backup RAM, memory card).
2. The CPU then executes the `NOP` and the `RTS`/`RTE` itself. The HLE never touches the CPU's
   internals: to go somewhere other than the caller, it writes the return address the `RTS`
   will pop (and the SR word an `RTE` will pop).
3. **Calling game code from the BIOS** (USER at $122, PLAYER_START $128, DEMO_END $12E,
   COIN_SOUND $134) works by pushing a continuation, a trampoline at $C10000 + 6n, and then the
   game routine's address. The `RTS` enters the game routine; when that routine returns, it
   lands on the continuation, and the HLE resumes the call it was in.
4. **The BIOS waiting for a frame** (the boot, between USER commands) parks the CPU in a real
   idle loop in the image: `STOP #$2000` then a `BRA` back to a trampoline. VBlank wakes it. The
   BIOS's own vector table (REG_SWPBIOS) points VBlank at the HLE's handler.

The jump table's other slots ($C00480-$C004BC and the CD-only calls) are plain `RTS`, as the
wiki's table shows for cart systems. The image's first $80 bytes are the BIOS vector table,
swapped with the cart's by REG_SWPBIOS/REG_SWPROM. $C00400 holds the system type ($80 MVS, $00
AES) and $C00401 the country.

## The boot (both modes)

Following the wiki's "Boot process", minus the self-tests:
- interrupts acknowledged;
- REG_LSPCMODE = $4000;
- the BIOS vectors, SFIX and SM1 selected;
- work RAM cleared;
- on MVS, backup RAM checked for "BACKUP RAM OK !",$80 at $D00010 and initialised with the
  documented values when it is missing (cab settings at $D0003A, the slot table at $D00124);
- the calendar read;
- the memory card probed.

Then the cart is selected: REG_CRTFIX, the cart's vectors (REG_SWPROM), and the cart's M1
mapped. **SM1 is not emulated.** The cart's M1 runs from power-on, and the HLE performs the
documented handshake from the 68000 side: command $03 (Z80 reset) and no slot-switch command
$01, since there is one slot.

BIOS RAM ($10F300-$10FFFF) is initialised:
- BIOS_SYSTEM_MODE;
- BIOS_MVS_FLAG ($80 MVS, $00 AES);
- BIOS_COUNTRY_CODE (Durian's region setting);
- BIOS_GAME_DIP, copied from backup RAM on MVS, else the defaults from the header's soft-DIP
  table for the region ($116/$11A/$11E);
- the player status bytes (CONTROLLER_SETUP: standard controllers).

The debug DIPs at header $10E stay 0.

## The USER protocol

| Step | MVS | AES |
|---|---|---|
| command 0 (init backup data) | only if the cart's NGH is not in the backup RAM slot table | always |
| command 1 (game's own eye-catcher) | never (as on MVS) | when header $114 = 1 |
| eye-catcher by the system ROM ($114 = 0) | **skipped**: Durian has no NEO-GEO logo animation (COMPAT) | skipped |
| command 2 (demo / attract) | after boot, and after each demo or game over | after boot; the game runs from here |
| command 3 (title) | when there are credits and the demo has ended | never |

Before each command the HLE:
- sets BIOS_USER_REQUEST;
- sets BIOS_SYSTEM_MODE = $80 (the game owns VBlank);
- sets SP = $10F300 and SR = $2700;
- jumps to $122.

**SYSTEM_RETURN** decides what comes next from the command that just ended and from the credits.

**Coins and starts (MVS)**. SYSTEM_IO runs once a frame: from the game's VBlank in game mode, or
from SYSTEM_INT1 in system mode. It works through the following steps:
- **Inputs.** It reads REG_P1CNT/P2CNT/STATUS_A/STATUS_B into BIOS_P1CURRENT etc. (positive
  logic; edges, and repeat every 8 frames after 16).
- **Coins.** It counts coin edges into the credits at $D00034/$D00035 (BCD, cab settings at
  $D0003A) and calls COIN_SOUND.
- **Start.** When a start button is pressed with enough credits (or free play, the hard DIP), it
  sets BIOS_START_FLAG and calls PLAYER_START. On return it deducts BIOS_CREDIT_DEC for each
  player whose start bit stayed set.
- **During the demo.** A coin, or the select button, calls DEMO_END: the game then leaves its
  demo through SYSTEM_RETURN, and the HLE issues command 3. Durian's model of how the system ROM
  breaks into a running demo; checked against the exit titles at M3/M5.
- **Compulsion start.** On the title, the BIOS counts down (BIOS_COMPULSION_TIMER, from cab
  setting $D00044) and, at zero, calls PLAYER_START for player 1.

On AES there are no credits: the game reads the start buttons through SYSTEM_IO's
BIOS_STATCHANGE and starts itself.

## The calls

| Call | HLE |
|---|---|
| SYSTEM_INT1 ($C00438) | the system-mode VBlank: acknowledge, kick the watchdog, MESS_OUT (unless BIOS_MESS_BUSY), SYSTEM_IO, the frame counters; RTE |
| SYSTEM_INT2 ($C0043E) | acknowledge the timer IRQ; auto-animation speed = 64 frames; RTE |
| SYSTEM_RETURN ($C00444) | above |
| SYSTEM_IO ($C0044A) | above |
| CREDIT_CHECK / CREDIT_DOWN | BIOS_CREDIT_DEC against $D00034/5 (MVS; AES: always enough) |
| READ_CALENDAR / SETUP_CALENDAR | BIOS_YEAR..SECOND in BCD from and to the uPD4990A model (`rtc.rs`): the host clock in the window, a fixed date headless (COMPAT "The calendar") |
| CARD ($C00468) | commands 0-7 on a 2 KiB 8-bit card in the documented format (header, directory, two FATs, 64-byte blocks), one card file per game |
| CARD_ERROR ($C0046E) | the documented command/error table: a message, a format (silent on MVS, a question on AES) or the full-card delete menu ("BIOS screens") |
| HOW_TO_PLAY ($C00474) | the command list at $10F300 animates Durian's how-to-play screen (SFIX pages 7-8) as a BIOS screen; returns when the list ends (COMPAT "HOW_TO_PLAY") |
| FIX_CLEAR ($C004C2) | fix map = tile $FF, columns 0 and 39 tile $20, palette 0 |
| LSP_1ST ($C004C8) | SCB2 = $0FFF, SCB3 = 0, SCB4 = $BE00, sprite 0's map = tile $FF |
| MESS_OUT ($C004CE) | the command interpreter (commands 0-D), from $10FF00 to BIOS_MESS_POINT, 5-deep sub-list stack |
| CONTROLLER_SETUP ($C004D4) | standard controllers (status 1, or 3 for player 1 with the mahjong hard DIP) |

## BIOS screens (`bios/ui.rs`)

The system ROM's own screens run inside the game's call. The call returns into the `UI_WAIT`
trampoline (`$C00720`, `NOP; RTS`); its dispatch steps the screen once a frame (reading the
buttons, kicking the watchdog) and pushes `UI_WAIT` again until the screen is done, when the
`RTS` returns to the game. The game's interrupts keep running. A screen saves the fix map, fix
palettes 14-15 and REG_BRDFIX, draws with the SFIX's opaque font ($200-$27F), and restores
them. CARD_ERROR's messages, format question and delete menu use it (COMPAT "Memory card"), and so
does HOW_TO_PLAY (COMPAT "HOW_TO_PLAY").

## Settings (frontend)

MVS or AES; region (Japan, USA, Europe); the arcade cabinet (free play, coins per credit for each
chute, demo sound: `Settings::cab`, applied at every power-on; COMPAT "The arcade cabinet"); the
soft DIPs (Settings › This game, M5; COMPAT "Soft DIPs"). MVS backup RAM (64 KiB) and the memory card
(2 KiB) are saved per game.
