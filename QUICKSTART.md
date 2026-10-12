# Durian: quick start

Durian is a Neo Geo emulator, Fruit Basket No. 21. It plays MVS and AES cartridges and has its
own library, a pause panel, save-state slots, rewind, fast-forward and resume where you left
off. **No BIOS file is needed, ever**: Durian runs its own clean-room BIOS, so never put
`neogeo.zip` beside your games (Durian refuses it).

It plays:
- **MAME-style zip sets** (`mslug.zip`, `kof96.zip`, ...). For a clone, keep the parent's zip,
  under its set name, in the same folder.
- **`.neo` files** (NeoSD).

Durian knows a set by the CRCs of its chips, so a renamed zip still plays (a clone's parent
excepted: Durian looks for it by its set name). The Fruit Basket
launcher, though, knows a Neo Geo zip by its file name (`mslug.zip` is the set `mslug`), so keep
MAME's set names there.

Carts with protection or encryption (CMC, PCM2, SMA, PVC: KOF '99 and later, Metal Slug 3 and
later, Garou and others) are refused until after v1.0.

## Run it

- **Windows**: unzip, then double-click `durian.exe` or run it from a terminal.
- **macOS** (x64 and arm64): run `tar xzf durian-*.tar.gz`, then `./durian`.
  - The binary isn't notarised, so the first launch may need *System Settings › Privacy &
    Security › Open Anyway*.
- **Linux**: run `tar xzf durian-*.tar.gz`, then `./durian`. It needs ALSA (`libasound2`) and an
  X11 or XWayland display.

With no arguments the **library** opens. Add your game folder in *Settings › System*, or give it
on the command line:

```
durian --library "D:\Games\NeoGeo"
durian "D:\Games\NeoGeo\mslug.zip"          # play straight away
durian --slot 2 mslug.zip                    # start from save-state slot 2 (1-8)
durian --no-resume mslug.zip                 # start fresh, without the resume point
durian --fullscreen --exit-on-quit mslug.zip # for launchers and the couch
```

`--fullscreen` is for that run only (nothing is saved). `--exit-on-quit` makes Quit in the pause
panel close the program instead of opening the library.

## Arcade or home

*Settings › System* chooses the machine. A change takes effect at the next power-on (F4):
- **MVS** (the arcade board, the default): insert a coin, then press START. The *Arcade cabinet*
  settings below it set free play, what a coin buys in each slot, and the demo sound.
- **AES** (the home console): START starts. Some games differ between the two (difficulty, blood,
  the attract mode).

*Region* (Japan, USA, Europe) picks each game's language. *Settings › This game* holds the
running game's own settings (its soft DIPs), from the next power-on.

## The picture

The Neo Geo's 304 visible columns are shown at 4:3, as a TV shows them. Integer scaling scales
the 224-line picture by whole steps.

## Keys (defaults, rebindable in Settings)

| Neo Geo | Keyboard | Gamepad |
|---|---|---|
| Joystick | arrows | D-pad |
| A / B / C / D | X / Z / S / A | South / East / West / North |
| START / SELECT | Enter / Right Shift | Start / Select |
| COIN | 1 | left bumper |
| SERVICE | 9 | left-stick click |

Esc pause, Tab fast-forward, Backspace (held) rewind, N frame step (paused), F5 save state, F7
load state, F2 the states screen, F6 write the save file now, F4 power-cycle, F11 full screen,
F12 screenshot.

## Files

Each game has one save file, `<data dir>/durian/saves/<set>.sav` (`%APPDATA%\durian\saves` on
Windows). It holds the 2 KiB memory card, then the MVS's 64 KiB backup RAM: settings,
bookkeeping and high scores. Save states sit beside the game as `<game>.s<N>.state`, each with a
picture; slot 9 is the resume point. A save state never rolls the memory card back.

## What runs

`docs/COMPAT.md` lists every game and test program checked, and what each title asks of the
BIOS.
