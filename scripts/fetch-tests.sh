#!/bin/sh
# Fetch the CPU test data into a tests directory (CI; scripts/fetch-tests.ps1 is the Windows twin,
# with the same pins). Needs git, curl, sha256sum.
#   sh scripts/fetch-tests.sh <tests dir>
#
# - SingleStepTests/z80 (MIT) at scripts/sst-z80-pin.txt into <tests dir>/z80 (v1: 1604 JSON files,
#   1.3 GB unpacked; cached between runs by the pin).
# - SingleStepTests/m68000 (MIT) at scripts/sst-m68k-pin.txt into <tests dir>/m68000 (132 MB).
# - zexdoc.com and zexall.com (Frank D. Cringle, GPL-2.0) from agn453/ZEXALL at a pinned commit,
#   SHA-256 checked, into <tests dir>/zex.
set -eu
DIR="$1"
mkdir -p "$DIR"
HERE="$(dirname "$0")"

SST="$(head -n1 "$HERE/sst-z80-pin.txt")"
if [ "$(git -C "$DIR/z80" rev-parse -q --verify HEAD 2>/dev/null)" != "$SST" ]; then
    rm -rf "$DIR/z80"
    git init -q "$DIR/z80"
    git -C "$DIR/z80" remote add origin https://github.com/SingleStepTests/z80.git
    git -C "$DIR/z80" fetch -q --depth 1 origin "$SST"
    git -C "$DIR/z80" checkout -q --detach FETCH_HEAD
    echo "z80 SST: $SST"
else
    echo "z80 SST: cached"
fi

ZEX_COMMIT=8f71d418bae69a476a5a0e5c6e122c8801b8d9f4
mkdir -p "$DIR/zex"
for pair in "zexdoc.com 34923a7ed82285d3038b2d54bd64899e12173eebb61f9d07b4fc72e78af2ae8f" \
            "zexall.com 6e2da55147a04f28d303d5da6a1e6b771557ac244653590a0f24a2d39c8537e8"; do
    set -- $pair
    if [ -f "$DIR/zex/$1" ] && echo "$2  $DIR/zex/$1" | sha256sum -c --quiet - 2>/dev/null; then
        echo "$1: cached"
    else
        curl -fsSL --retry 3 -o "$DIR/zex/$1" "https://raw.githubusercontent.com/agn453/ZEXALL/$ZEX_COMMIT/$1"
        echo "$2  $DIR/zex/$1" | sha256sum -c --quiet - || { echo "$1: checksum mismatch" >&2; rm -f "$DIR/zex/$1"; exit 1; }
        echo "$1: $ZEX_COMMIT"
    fi
done

M68K="$(head -n1 "$HERE/sst-m68k-pin.txt")"
if [ "$(git -C "$DIR/m68000" rev-parse -q --verify HEAD 2>/dev/null)" != "$M68K" ]; then
    rm -rf "$DIR/m68000"
    git init -q "$DIR/m68000"
    git -C "$DIR/m68000" remote add origin https://github.com/SingleStepTests/m68000.git
    git -C "$DIR/m68000" fetch -q --depth 1 origin "$M68K"
    git -C "$DIR/m68000" checkout -q --detach FETCH_HEAD
    echo "m68000 SST: $M68K"
else
    echo "m68000 SST: cached"
fi
