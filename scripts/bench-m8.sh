#!/usr/bin/env bash
# The M8 speed gate: `durian --bench` on each exit title, best of two runs. Each row runs an MVS
# (USA, free play off) from power-on with its input script to a fixed frame and must end on that
# frame's pinned golden (tests/golden.toml: the core is deterministic, so the hash is the same on
# every machine). Gate, per title, on the better of its two runs: p99 <= 16.7 ms (the 99th
# percentile frame time over frames 61..N) and fps >= the MVS's 59.19 (15625/264). worst and
# worst60 are reported, not gated.
#
#   scripts/bench-m8.sh ROMS      # ROMS: the folder holding the six exit zip sets (DURIAN_ROMS)
#
# It builds the shipped profile first (`--profile dist`: fat LTO, one codegen unit, as
# release.yml does). Never judge speed under `--release`. `--bench` keeps no save: it never
# reads or writes beside the ROMs.
set -euo pipefail
roms="${1:?usage: scripts/bench-m8.sh ROMS}"
cd "$(dirname "$0")/.."
cargo build --profile dist -p durian-frontend
durian=target/dist/durian
[ -x "$durian" ] || durian=target/dist/durian.exe

# frames | input script | zip set | expected hash (golden.toml) | what is on screen at the end
rows=(
  "3000|tests/inputs/mslug-mvs-coin.toml|mslug.zip|1cc07b21b505beed|Metal Slug in play, mission 1 (mslug-mvs play-3000)"
  "3000|tests/inputs/checkpoint-mvs.toml|kof96.zip|e510e65f2b3c1545|KOF '96 in the first fight (kof96-mvs cp-3000)"
  "3000|tests/inputs/checkpoint-mvs.toml|blazstar.zip|2ccea2baf6f23ef3|Blazing Star in the first stage (blazstar-mvs cp-3000)"
  "3000|tests/inputs/checkpoint-mvs.toml|tophuntr.zip|8d942f505ccdd22d|Top Hunter in the first stage (tophuntr-mvs cp-3000)"
  "3000|tests/inputs/checkpoint-mvs.toml|samsho2.zip|61f4ba442ae26d5d|Samurai Shodown II in the first fight (samsho2-mvs cp-3000)"
  "1700|tests/inputs/checkpoint-mvs.toml|pbobblen.zip|606d28e3a037a37a|Puzzle Bobble's continue screen after round 1 (pbobblen-mvs cp-1700)"
)

fail=0
for row in "${rows[@]}"; do
  IFS='|' read -r frames input set want what <<<"$row"
  best_p99=""
  best_fps=""
  for run in 1 2; do
    line=$("$durian" --bench "$frames" --input "$input" "$roms/$set")
    echo "run $run: $line"
    got=${line##*hash=}
    if [ "$got" != "$want" ]; then
      echo "  HASH MISMATCH ($what): got $got, want $want"
      fail=1
    fi
    p99=$(sed -n 's/.* p99=\([0-9.]*\)ms.*/\1/p' <<<"$line")
    fps=$(sed -n 's/.* fps=\([0-9.]*\) .*/\1/p' <<<"$line")
    if [ -z "$best_p99" ] || awk -v a="$p99" -v b="$best_p99" 'BEGIN { exit !(a < b) }'; then
      best_p99=$p99
      best_fps=$fps
    fi
  done
  if awk -v p="$best_p99" -v f="$best_fps" 'BEGIN { exit !(p <= 16.7 && f >= 59.19) }'; then
    echo "  PASS  $what: p99 ${best_p99}ms, ${best_fps} fps"
  else
    echo "  FAIL  $what: p99 ${best_p99}ms, ${best_fps} fps (gate: p99 <= 16.7ms, fps >= 59.19)"
    fail=1
  fi
done
exit $fail
