<#
.SYNOPSIS
  Fetch the CPU test data into tools/tests (gitignored). Same pins as scripts/fetch-tests.sh
  (which CI runs).

  - SingleStepTests/z80 (MIT) at scripts/sst-z80-pin.txt -> $DURIAN_TESTS_DIR/z80 (1.3 GB unpacked)
  - SingleStepTests/m68000 (MIT) at scripts/sst-m68k-pin.txt -> $DURIAN_TESTS_DIR/m68000 (132 MB)
  - zexdoc.com / zexall.com (Frank D. Cringle, GPL-2.0) from agn453/ZEXALL at a pinned commit,
    SHA-256 checked -> $DURIAN_TESTS_DIR/zex

.PARAMETER TestsDir
  Defaults to $env:DURIAN_TESTS_DIR, else <repo>/tools/tests.
#>
[CmdletBinding()]
param(
    [string]$TestsDir
)
$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
if (-not $TestsDir) {
    $TestsDir = if ($env:DURIAN_TESTS_DIR) { $env:DURIAN_TESTS_DIR } else { Join-Path $here '..\tools\tests' }
}
New-Item -ItemType Directory -Force $TestsDir | Out-Null
$TestsDir = (Resolve-Path $TestsDir).Path

$sst = (Get-Content (Join-Path $here 'sst-z80-pin.txt') -TotalCount 1).Trim()
$sstDir = Join-Path $TestsDir 'z80'
if (-not (Test-Path (Join-Path $sstDir '.git'))) {
    git init -q $sstDir
    git -C $sstDir remote add origin https://github.com/SingleStepTests/z80.git
}
if ((git -C $sstDir rev-parse -q --verify HEAD 2>$null) -ne $sst) {
    git -C $sstDir fetch -q --depth 1 origin $sst
    git -C $sstDir checkout -q --detach FETCH_HEAD
    Write-Host "z80 SST: $sst"
} else {
    Write-Host 'z80 SST: cached'
}

$zexCommit = '8f71d418bae69a476a5a0e5c6e122c8801b8d9f4'
$zexDir = Join-Path $TestsDir 'zex'
New-Item -ItemType Directory -Force $zexDir | Out-Null
$zex = @{
    'zexdoc.com' = '34923a7ed82285d3038b2d54bd64899e12173eebb61f9d07b4fc72e78af2ae8f'
    'zexall.com' = '6e2da55147a04f28d303d5da6a1e6b771557ac244653590a0f24a2d39c8537e8'
}
foreach ($name in $zex.Keys) {
    $p = Join-Path $zexDir $name
    if ((Test-Path $p) -and ((Get-FileHash $p -Algorithm SHA256).Hash.ToLowerInvariant() -eq $zex[$name])) {
        Write-Host "${name}: cached"
        continue
    }
    Invoke-WebRequest -Uri "https://raw.githubusercontent.com/agn453/ZEXALL/$zexCommit/$name" -OutFile $p -UseBasicParsing
    $got = (Get-FileHash $p -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($got -ne $zex[$name]) { Remove-Item $p; throw "${name}: checksum mismatch ($got)" }
    Write-Host "${name}: $zexCommit"
}

$m68k = (Get-Content (Join-Path $here 'sst-m68k-pin.txt') -TotalCount 1).Trim()
$m68kDir = Join-Path $TestsDir 'm68000'
if (-not (Test-Path (Join-Path $m68kDir '.git'))) {
    git init -q $m68kDir
    git -C $m68kDir remote add origin https://github.com/SingleStepTests/m68000.git
}
if ((git -C $m68kDir rev-parse -q --verify HEAD 2>$null) -ne $m68k) {
    git -C $m68kDir fetch -q --depth 1 origin $m68k
    git -C $m68kDir checkout -q --detach FETCH_HEAD
    Write-Host "m68000 SST: $m68k"
} else {
    Write-Host 'm68000 SST: cached'
}

Write-Host ""
Write-Host "done. set:  `$env:DURIAN_TESTS_DIR = `"$TestsDir`""
