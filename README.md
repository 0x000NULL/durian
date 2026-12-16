# Durian

Durian is a Neo Geo emulator for Windows, macOS and Linux, part of Fruit Basket: 15 console emulators and one launcher; its own BIOS, so no BIOS file needed.

[![Download the Fruit Basket launcher](https://img.shields.io/badge/download-Fruit%20Basket%20launcher-c0392b)](https://projects.ethanaldrich.net/fruit-basket/launcher/) [![Latest release](https://img.shields.io/github/v/release/0x000NULL/durian?label=release)](https://github.com/0x000NULL/durian/releases/latest) [![GitHub downloads](https://img.shields.io/github/downloads/0x000NULL/durian/total?label=GitHub%20downloads)](https://github.com/0x000NULL/durian/releases) [![License: MIT](https://img.shields.io/github/license/0x000NULL/durian)](LICENSE)

Or download Durian alone: https://projects.ethanaldrich.net/fruit-basket/durian/ · Compatibility list: https://projects.ethanaldrich.net/fruit-basket/durian/compat.txt.html

Durian is a Neo Geo (MVS/AES cartridge) emulator, No. 21 in the Fruit Basket series. It has its
own BIOS, so you don't need a BIOS file. It's written in Rust. I wrote up how the BIOS works here:
[A Neo Geo BIOS written from scratch](https://ethanaldrich.org/blog/durian-neo-geo-bios).

v1.0.0 came out on 2026-10-13. Every exit title plays on MVS and AES. The desktop
build is on the Fruit Basket site and in its launcher. Launcher v1.4.0 and later recognise Neo Geo
zip sets. Durian is also in the Fruit Basket apps: Android v0.6.0 and TestFlight 0.8.0.
`QUICKSTART.md` covers running it.

- `docs/ROM-FORMAT.md` covers the games it opens: MAME-style zip sets and `.neo` files.
- `docs/COMPAT.md` lists what runs.
- `docs/SOURCES.md` records how it was built.
- `docs/ffi-v1.4.md` is the C ABI the Fruit Basket iOS and Android apps link (CORE-ABI v1.4).
- `CONTRIBUTING.md` covers building, testing and the project's rules.

## How it's built

Most of this code is written by an AI coding agent. I set the rules it works under and the
documents it can use. I write some of the code myself and review the rest. I test the builds by
hand and decide what ships. `docs/SOURCES.md` lists what it's written from, and
`docs/COMPAT.md` lists what was tested.

## Licence

MIT licensed (see `LICENSE`). The MIT License doesn't cover the Fruit Basket and Durian names,
marks and icons. See `NOTICE`.
