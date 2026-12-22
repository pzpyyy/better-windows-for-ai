<#
.SYNOPSIS
    Better AI Windows — optional CLI bootstrapper (PowerShell 5.1 & 7 compatible).
.DESCRIPTION
    Resolves the Rust `baw.exe` CLI (repo root -> target\release -> PATH; builds it with
    `cargo build --release` when Rust is installed), runs `baw doctor`, and optionally
    dispatches selected modules.
#>
[CmdletBinding()]
param(
    [switch]$DoctorOnly,
    [string[]]$Modules = @(),
    [switch]$DryRun
)

$ErrorActionPreference = 'Stop'
$repoRoot = Split-Path -Parent $MyInvocation.MyCommand.Path

function Find-Baw {
    $candidates = @(
        (Join-Path $repoRoot 'baw.exe'),
        (Join-Path $repoRoot 'target\release\baw.exe'),
        (Join-Path $repoRoot 'target\debug\baw.exe')
    )
    foreach ($c in $candidates) {
        if (Test-Path -LiteralPath $c) { return $c }
    }
    $cmd = Get-Command 'baw' -ErrorAction SilentlyContinue
    if ($cmd -and $cmd.Source) { return $cmd.Source }
    return $null
}

$baw = Find-Baw
if (-not $baw) {
    $cargo = Get-Command 'cargo' -ErrorAction SilentlyContinue
    if ($cargo) {
        Write-Host '[Step 0] baw.exe not found - building with cargo (cargo build --release)...' -ForegroundColor Yellow
        Push-Location $repoRoot
        $prevEap = $ErrorActionPreference
        $cargoCode = 1
        try {
            $ErrorActionPreference = 'Continue'
            & cargo build --release 2>&1 | ForEach-Object { Write-Host $_ }
            $cargoCode = $LASTEXITCODE
        } finally {
            $ErrorActionPreference = $prevEap
            Pop-Location
        }
        if ($cargoCode -ne 0) { Write-Error 'cargo build --release failed.' }
        $baw = Find-Baw
    }
}
if (-not $baw) {
    Write-Warning 'baw.exe not found and Rust/cargo is not installed.'
    Write-Host 'Option A: download baw.exe from https://github.com/ziqingziqing/better-ai-windows/releases and place it next to bootstrap.ps1' -ForegroundColor Yellow
    Write-Host 'Option B: install Rust:  winget install --id Rustlang.Rustup --scope user --accept-package-agreements --accept-source-agreements' -ForegroundColor Cyan
    exit 1
}

Write-Host "[Step 0] baw CLI: $baw" -ForegroundColor Green
& $baw doctor
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

if ($DoctorOnly -or ($Modules.Count -eq 0)) {
    Write-Host "`nTip: Hand this repository's SKILL.md to your Coding Agent (Claude Code / Antigravity / Codex / Cursor / DSH) for interactive setup." -ForegroundColor Cyan
    exit 0
}

$psModMap = @{
    'cli'       = 'scripts\modules\01-cli-scoop.ps1'
    'search'    = 'scripts\modules\02-search-everything.ps1'
    'os-unlock' = 'scripts\modules\03-os-unlock.ps1'
    'mac-feel'  = 'scripts\modules\04-mac-feel.ps1'
    'privacy'   = 'scripts\modules\06-privacy-safe.ps1'
}

$flatModules = @()
foreach ($entry in $Modules) {
    foreach ($part in ($entry -split ',')) {
        $trimmed = $part.Trim()
        if ($trimmed) { $flatModules += $trimmed }
    }
}

foreach ($m in $flatModules) {
    $global:LASTEXITCODE = 0
    if ($psModMap.ContainsKey($m)) {
        $target = Join-Path $repoRoot $psModMap[$m]
        Write-Host "`n=== Running module: $m ===" -ForegroundColor Cyan
        if ($DryRun) { & $target -DryRun } else { & $target }
    } elseif ($m -eq 'zones') {
        Write-Host "`n=== Running module: zones ===" -ForegroundColor Cyan
        if ($DryRun) { & $baw zone init --mode register-only --dry-run } else { & $baw zone init --mode register-only }
    } elseif ($m -eq 'agent-sync') {
        Write-Host "`n=== Running module: agent-sync ===" -ForegroundColor Cyan
        if ($DryRun) { & $baw agent-sync sync --dry-run } else { & $baw agent-sync sync }
    } else {
        Write-Error "Unknown module: $m (valid: cli, search, os-unlock, mac-feel, zones, privacy, agent-sync)"
    }
    if ($LASTEXITCODE -ne 0) {
        Write-Warning "Module '$m' failed (exit code $LASTEXITCODE)."
        exit $LASTEXITCODE
    }
}
