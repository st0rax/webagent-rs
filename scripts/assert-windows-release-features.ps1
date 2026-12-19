# Fail-closed: Windows-Release-EXE muss `chat`/`tui` gelinkt haben.
# Ohne Feature `tui` kompiliert nur der Stub:
#   "webagent chat requires building with `--features tui`"
# Der String darf in der Produkt-EXE nicht vorkommen (Gap v0.12.19–0.12.21).
param(
    [Parameter(Mandatory = $true)]
    [string]$Exe
)

$ErrorActionPreference = 'Stop'
if (-not (Test-Path -LiteralPath $Exe)) {
    throw "EXE fehlt: $Exe"
}

$bytes = [System.IO.File]::ReadAllBytes((Resolve-Path -LiteralPath $Exe))
$text = [System.Text.Encoding]::ASCII.GetString($bytes)
$stub = 'webagent chat requires building with'
if ($text.Contains($stub)) {
    throw @"
Windows-Release ohne Feature tui: Stub-String gefunden.
EXE: $Exe
Erwartet: cargo build --release mit default=[webview,tui] bzw. --features tui.
"@
}

Write-Host "OK: kein chat-ohne-tui-Stub in $Exe"
