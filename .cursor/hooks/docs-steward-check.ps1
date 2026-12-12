# Soft Docs-Steward check on agent stop.
# Fail-open: never blocks; at most one follow-up reminder.
# Reminds when code paths changed without CURRENT_WORK in the same wave,
# and always restates GitHub-Release binary as product truth.

$ErrorActionPreference = 'Continue'
$inputJson = [Console]::In.ReadToEnd()

function Emit-Empty {
    Write-Output '{}'
    exit 0
}

function Emit-Followup([string]$msg) {
    $payload = @{ followup_message = $msg } | ConvertTo-Json -Compress
    Write-Output $payload
    exit 0
}

try {
    $root = (git rev-parse --show-toplevel 2>$null)
    if (-not $root) { Emit-Empty }
    Set-Location $root

    $names = New-Object System.Collections.Generic.HashSet[string]
    foreach ($line in @(git diff --name-only HEAD 2>$null)) {
        if ($line) { [void]$names.Add($line.Trim().Replace('\', '/')) }
    }
    foreach ($line in @(git diff --cached --name-only 2>$null)) {
        if ($line) { [void]$names.Add($line.Trim().Replace('\', '/')) }
    }
    foreach ($line in @(git diff --name-only origin/master...HEAD 2>$null)) {
        if ($line) { [void]$names.Add($line.Trim().Replace('\', '/')) }
    }
    $porcelain = git status --porcelain 2>$null
    if ($porcelain) {
        foreach ($line in @($porcelain)) {
            if ($line.Length -ge 4) {
                $p = $line.Substring(3).Trim().Replace('\', '/')
                if ($p -match ' -> ') { $p = ($p -split ' -> ')[-1] }
                if ($p) { [void]$names.Add($p) }
            }
        }
    }

    if ($names.Count -eq 0) { Emit-Empty }

    $codeHit = $false
    $docsHit = $false
    foreach ($n in $names) {
        if ($n -match '^(src/|crates/|Cargo\.(toml|lock)$)') { $codeHit = $true }
        if ($n -eq 'docs/CURRENT_WORK.md' -or $n -eq 'docs/CURRENT_WORK.json') {
            $docsHit = $true
        }
    }

    if (-not $codeHit) { Emit-Empty }
    if ($docsHit) { Emit-Empty }

    Emit-Followup @"
Docs-Steward: Code geaendert, aber docs/CURRENT_WORK.md|.json nicht in derselben Welle.
Vor 'fertig': CURRENT_WORK aktualisieren, pushen, und bei Ship Tag/GitHub-Release-Asset so dass webagent.exe auf GitHub dem Ship entspricht. Spielewiese-only ohne GitHub-Publish = nicht erledigt. Siehe .cursor/rules/docs-steward.mdc und docs/ops/docs-steward.md.
"@
}
catch {
    Emit-Empty
}
