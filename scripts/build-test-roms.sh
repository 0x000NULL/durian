#!/bin/sh
# Builds Durian's own test programs (tests/roms/<name>/) into tests/roms/bin/<name>.neo plus
# bin/MANIFEST (sha256 of every source and output). Runs in Ubuntu 24.04 (build-test-roms.ps1
# starts the container); the pinned ngdevkit-toolchain .deb is cached in $CACHE.
#   sh scripts/build-test-roms.sh [CACHE]
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
CACHE=${1:-$ROOT/tools/cache}
mkdir -p "$CACHE"
read -r DEB SHA URL <<PIN
$(grep -v '^#' "$ROOT/scripts/rom-toolchain-pin.txt")
PIN
if ! command -v m68k-neogeo-elf-gcc >/dev/null 2>&1; then
    [ -f "$CACHE/$DEB" ] || curl -fsSL -o "$CACHE/$DEB" "$URL$DEB"
    echo "$SHA  $CACHE/$DEB" | sha256sum -c -
    apt-get -o Acquire::Retries=5 update -qq
    apt-get install -y -qq "$CACHE/$DEB" python3 >/dev/null
fi
PATH=/usr/bin:$PATH
CC=m68k-neogeo-elf-gcc
OBJCOPY=m68k-neogeo-elf-objcopy
AS80=z80-neogeo-ihx-sdasz80
LD80=z80-neogeo-ihx-sdldz80
OUT=$ROOT/tests/roms/bin
WORK=$(mktemp -d)
mkdir -p "$OUT"
CFLAGS="-m68000 -Os -ffreestanding -fno-builtin -nostdlib -Wall -Werror -fomit-frame-pointer -I$ROOT/tests/roms/common"

# the shared M1: assembled once
"$AS80" -o "$WORK/m1.rel" "$ROOT/tests/roms/common/m1.s"
"$LD80" -i "$WORK/m1.ihx" "$WORK/m1.rel" >/dev/null
$OBJCOPY -I ihex -O binary --gap-fill 0xff --pad-to 0x20000 "$WORK/m1.ihx" "$WORK/m1.bin"

# generated sources must match their generators
python3 "$ROOT/scripts/make-lspc-tiles.py" --check

for dir in "$ROOT"/tests/roms/*/; do
    name=$(basename "$dir")
    case $name in common|bin) continue ;; esac
    NGH=$(cat "$dir/NGH")
    w=$WORK/$name
    mkdir -p "$w"
    for pass in 1 2; do
        # pass 1 learns the P size; pass 2 bakes it into the header
        PSZ=$( [ "$pass" = 1 ] && echo 0 || stat -c %s "$w/p.bin" )
        $CC $CFLAGS -DNGH=0x$NGH -DP_SIZE=$PSZ -T "$ROOT/tests/roms/common/durian.ld" -o "$w/rom.elf" \
            "$ROOT/tests/roms/common/crt0.S" "$ROOT/tests/roms/common/common.c" "$dir"/*.c -lgcc
        $OBJCOPY -O binary "$w/rom.elf" "$w/p.bin"
    done
    S=$ROOT/durian-core/src/video/font.bin
    python3 - "$S" "$w/s.bin" <<'PY'
import sys
d = open(sys.argv[1], "rb").read()
open(sys.argv[2], "wb").write(d + b"\0" * (0x20000 - len(d)))
PY
    if [ -f "$dir/c.bin" ]; then C=$dir/c.bin; else head -c 128 /dev/zero > "$w/c.bin"; C=$w/c.bin; fi
    python3 "$ROOT/scripts/pack-neo.py" "$OUT/$name.neo" --name "Durian $name" --ngh "0x$NGH" \
        --p "$w/p.bin" --s "$w/s.bin" --m "$WORK/m1.bin" --c "$C"
    echo "built $name.neo ($(stat -c %s "$OUT/$name.neo") bytes)"
done

# MANIFEST: every source, then every output (own_roms_are_current checks it)
cd "$ROOT"
{
    find tests/roms -type f ! -path 'tests/roms/bin/*' | LC_ALL=C sort | xargs sha256sum
    find durian-core/src/video/font.bin scripts/build-test-roms.sh scripts/make-lspc-tiles.py scripts/pack-neo.py scripts/rom-toolchain-pin.txt | LC_ALL=C sort | xargs sha256sum
    find tests/roms/bin -name '*.neo' | LC_ALL=C sort | xargs sha256sum
} > tests/roms/bin/MANIFEST
rm -rf "$WORK"
