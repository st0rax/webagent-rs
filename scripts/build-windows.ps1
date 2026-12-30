# Failsafe Windows release build for webagent-rs (GNU toolchain).
# Usage: powershell -ExecutionPolicy Bypass -File scripts/build-windows.ps1 [-Features webview]
# - Auto-detects WinLibs (WinGet install) and sets PATH/RUSTUP_TOOLCHAIN.
# - Adds the WinLibs x86_64-w64-mingw32 lib dir for -lws2_32/-lntdll/etc when present.
# - Prints exact errors and exits non-zero on failure.
param(
  [string]$Features = "webview",
  [string]$Profile = "release",
  [string]$Toolchain = "stable-x86_64-pc-windows-gnu"
)

$ErrorActionPreference = "Stop"
function Fail($msg) { Write-Error $msg; exit 1 }

# 1) Locate WinLibs (gcc) deterministically.
$gcc = $null
$pkg = $null
$pkgBase = Join-Path $env:LOCALAPPDATA "Microsoft\WinGet\Packages"
if (Test-Path $pkgBase) {
  $pkg = Get-ChildItem $pkgBase -Directory -Filter "BrechtSanders.WinLibs.POSIX.UCRT_*" -ErrorAction SilentlyContinue |
    Sort-Object LastWriteTime -Descending | Select-Object -First 1
  if ($pkg) {
    $cand = Join-Path $pkg.FullName "mingw64\bin\gcc.exe"
    if (Test-Path $cand) { $gcc = $cand }
  }
}
if (-not $gcc) {
  # fall back to any gcc on PATH
  $cmd = Get-Command gcc.exe -ErrorAction SilentlyContinue
  if ($cmd) { $gcc = $cmd.Source }
}
if (-not $gcc) { Fail "WinLibs gcc.exe not found. Install BrechtSanders.WinLibs.POSIX.UCRT via WinGet or ensure gcc is on PATH." }

$mingwBin = Split-Path $gcc -Parent
$mingwRoot = Split-Path $mingwBin -Parent
# 2) Set environment for this process only.
$env:Path = "$mingwBin;$env:Path"
$env:RUSTUP_TOOLCHAIN = $Toolchain
# Ensure native import libs are discoverable (this env needs the mingw64 target lib dir).
$mingwLib = Join-Path $mingwRoot "x86_64-w64-mingw32\lib"
if (Test-Path (Join-Path $mingwLib "libws2_32.a")) {
  $env:RUSTFLAGS = "-L native=$mingwLib"
  Write-Host "native-lib: $mingwLib"
} else {
  # clear potentially wrong RUSTFLAGS
  if ($env:RUSTFLAGS -match "-L\s*native=") {
    Write-Host "NOTE: clearing RUSTFLAGS (was: $env:RUSTFLAGS) to avoid wrong lib path"
    Remove-Item Env:\RUSTFLAGS -ErrorAction SilentlyContinue
  }
}

# 3) Show config.
Write-Host "== webagent-rs build =="
Write-Host "gcc:       $gcc"
Write-Host "toolchain: $Toolchain"
Write-Host "features:  $Features"
Write-Host "profile:   $Profile"
Write-Host "cwd:       $(Get-Location)"

# 4) Verify toolchain.
$tcList = (& rustup toolchain list 2>&1 | Out-String)
if ($LASTEXITCODE -ne 0) { Fail "rustup toolchain list failed: $tcList" }
if ($tcList -notmatch [regex]::Escape($Toolchain)) { Fail "Required toolchain '$Toolchain' not installed. Installed: $tcList" }

# 5) Build.
$buildArgs = @("build", "--profile", $Profile)
if ($Features -and $Features -ne "") { $buildArgs += @("--features", $Features) }
Write-Host "cmd: cargo $($buildArgs -join ' ')"
& cargo @buildArgs
$code = $LASTEXITCODE
if ($code -ne 0) { Fail "cargo build failed with exit code $code" }

# 6) Report artifact.
$exe = Join-Path (Get-Location) "target\$Profile\webagent.exe"
if (-not (Test-Path $exe)) { $exe = Join-Path (Get-Location) "target\release\webagent.exe" }
if (Test-Path $exe) {
  $it = Get-Item $exe
  Write-Host "BUILD_OK exe=$($it.FullName) size=$($it.Length) mtime=$($it.LastWriteTime.ToString('o'))"
} else {
  Write-Host "BUILD_OK but webagent.exe not found under target/$Profile (check profile name)"
}
exit 0
