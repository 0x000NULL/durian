#!/bin/sh
# Fetches the public test programs into DIR (DURIAN_TESTS_DIR), each pinned by SHA-256.
# M0: none yet; the CPU SingleStepTests arrive with the CPU copies (M1).
#   sh scripts/fetch-tests.sh tools/tests
set -eu
DIR=${1:-tools/tests}
mkdir -p "$DIR"
echo "test programs in $DIR"
