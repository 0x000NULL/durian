# Durian

Durian is a Neo Geo (MVS/AES cartridge) emulator, No. 21 in the Fruit Basket series. It has its
own clean-room BIOS, so you need no BIOS file. It's written in Rust.

**Status: v1.0.0, released 2026-10-13.** Every exit title plays on MVS and AES. The desktop
build is on the Fruit Basket site and in its launcher (v1.4.0 and later recognise Neo Geo zip
sets). Durian is also in the Fruit Basket apps: Android v0.6.0 and TestFlight 0.8.0.
`QUICKSTART.md` covers running it.

- `docs/ROM-FORMAT.md` covers the games it opens: MAME-style zip sets and `.neo` files.
- `docs/COMPAT.md` lists what runs.
- `docs/CLEAN-ROOM.md` records how it was built.
- `docs/ffi-v1.4.md` is the C ABI the Fruit Basket iOS and Android apps link (CORE-ABI v1.4).
- `CONTRIBUTING.md` covers building, testing and the project's rules.

MIT licensed (see `LICENSE`). The Fruit Basket and Durian names, marks and icons are not covered
by the MIT License; see `NOTICE`.
