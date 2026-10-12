# Fetches the public test programs into DIR (DURIAN_TESTS_DIR), each pinned by SHA-256.
# M0: none yet; the CPU SingleStepTests arrive with the CPU copies (M1).
param([string]$Dir = "tools/tests")
$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force $Dir | Out-Null
Write-Output "test programs in $Dir"
