# Changelog

## v1.0.0 — 2026-10-13

Durian's first public release.

- Neo Geo MVS and AES carts: MAME-style zip sets (a clone with its parent's zip beside it) and
  `.neo` files. No BIOS file: Durian's own clean-room BIOS boots every game.
- The 68000, the Z80, the LSPC (sprites, shrinking, the fix layer) and the YM2610 (FM, SSG,
  ADPCM-A and -B).
- The BIOS's own services: coins and credits, the memory card with its error screens, the
  calendar, each game's settings (soft DIPs), and the how-to-play screen.
- The desktop player: a library, a pause panel, eight save-state slots plus resume, rewind,
  fast-forward, screenshots, and the arcade cabinet's settings (free play, coinage, demo sound).
- durian-ffi for the Fruit Basket iOS and Android apps (CORE-ABI v1.4).

Shipped on the site feed, recognised by launcher v1.4.0 (its `members` field claims Neo Geo zip
sets), and in the apps: Android v0.6.0 and TestFlight 0.8.0 (build 20261013.0351), the first
core on CORE-ABI v1.4.
