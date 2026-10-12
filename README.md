# Durian

Durian is a Neo Geo (MVS/AES cartridge) emulator, No. 21 in the Fruit Basket series. It has its
own clean-room BIOS, so you need no BIOS file. It's written in Rust.

**Status: in development (M6 of 8).** Every exit title plays on MVS and AES. There is no release
before v1.0. `QUICKSTART.md` covers running it.

- `docs/ROM-FORMAT.md` covers the games it opens: MAME-style zip sets and `.neo` files.
- `docs/COMPAT.md` lists what runs.
- `docs/CLEAN-ROOM.md` records how it was built.
- `docs/ffi-v1.4.md` is the C ABI the Fruit Basket iOS and Android apps link (CORE-ABI v1.4).

MIT licensed.
