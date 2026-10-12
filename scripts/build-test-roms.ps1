# Builds Durian's test programs in an Ubuntu 24.04 container (Docker), the toolchain .deb cached
# in tools/cache. Rebuild and commit tests/roms/bin after any change to tests/roms.
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
docker run --rm -v "${root}:/durian" -w /durian ubuntu:24.04 sh -c "apt-get -o Acquire::Retries=5 update -qq && apt-get install -y -qq curl ca-certificates >/dev/null && sh scripts/build-test-roms.sh /durian/tools/cache"
if ($LASTEXITCODE -ne 0) { throw "build-test-roms failed ($LASTEXITCODE)" }
