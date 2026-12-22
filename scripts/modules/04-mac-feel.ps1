<#
.SYNOPSIS
    Optional MacBook-like productivity utilities (QuickLook & PowerToys, zero-UAC user scope).
#>
[CmdletBinding()]
param(
    [switch]$SkipQuickLook,
    [switch]$SkipPowerToys,
    [switch]$AutostartQuickLook,
    [string]$ScoopDir = '',
    [string]$StateDir = (Join-Path $env:USERPROFILE '.better-ai-windows'),
    [switch]$Restore,
    [switch]$DryRun
)

$ErrorActionPreference = 'Stop'

function Resolve-ScoopDir([string]$Explicit, [string]$StatePath) {
    if ($Explicit) { return $Explicit }
    if ($env:SCOOP) { return $env:SCOOP }
    $regScoop = [Environment]::GetEnvironmentVariable('SCOOP', 'User')
    if ($regScoop) { return $regScoop }
    $cfgPath = Join-Path $StatePath 'config.json'
    if (Test-Path $cfgPath) {
        try {
            $cfg = [System.IO.File]::ReadAllText($cfgPath, [System.Text.Encoding]::UTF8) | ConvertFrom-Json
            if ($cfg.scoop_dir) { return [string]$cfg.scoop_dir }
        } catch {}
    }
    return (Join-Path $env:USERPROFILE 'scoop')
}

$ScoopDir = Resolve-ScoopDir -Explicit $ScoopDir -StatePath $StateDir
$shimsDir = Join-Path $ScoopDir 'shims'
if ((Test-Path $shimsDir) -and (($env:PATH -split ';') -notcontains $shimsDir)) {
    $env:PATH = "$shimsDir;$env:PATH"
}

Write-Host "[04-mac-feel] QuickLook=$(-not $SkipQuickLook) | PowerToys=$(-not $SkipPowerToys) | ScoopDir=$ScoopDir" -ForegroundColor Cyan
if ($Restore) {
    $runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
    if ($DryRun) {
        Write-Host "[DRY-RUN] Would remove HKCU Run value 'QuickLook_BetterAIWin' (installed apps stay intact)." -ForegroundColor Yellow
        exit 0
    }
    if (Test-Path $runKey) {
        Remove-ItemProperty -Path $runKey -Name 'QuickLook_BetterAIWin' -ErrorAction SilentlyContinue
    }
    Write-Host "[OK] Removed QuickLook autostart entry 'QuickLook_BetterAIWin' (apps left installed)." -ForegroundColor Green
    exit 0
}
if ($DryRun) {
    Write-Host "[DRY-RUN] Would install QuickLook (Scoop extras) and Microsoft.PowerToys (winget --scope user)." -ForegroundColor Yellow
    exit 0
}

if (-not $SkipQuickLook) {
    $buckets = & scoop bucket list 2>$null
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    if (-not ($buckets -match 'extras')) {
        & scoop bucket add extras
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    }
    & scoop install extras/quicklook
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    $qlExe = Join-Path $ScoopDir 'apps\quicklook\current\QuickLook.exe'
    if (-not (Test-Path -LiteralPath $qlExe -PathType Leaf)) {
        Write-Error "[ERR] QuickLook install did not create $qlExe"
        exit 1
    }
    if ($AutostartQuickLook -and (Test-Path $qlExe)) {
        Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'QuickLook_BetterAIWin' -Value "`"$qlExe`" /autorun"
    }
    if ((Test-Path $qlExe) -and -not (Get-Process -Name 'QuickLook' -ErrorAction SilentlyContinue)) {
        Start-Process -FilePath $qlExe -WindowStyle Hidden
    }
}

if (-not $SkipPowerToys) {
    $wg = Get-Command winget -ErrorAction SilentlyContinue
    if ($wg) {
        & winget install --id Microsoft.PowerToys --scope user --silent --accept-package-agreements --accept-source-agreements --disable-interactivity
        if ($LASTEXITCODE -ne 0) {
            $installCode = $LASTEXITCODE
            $installed = & winget list --id Microsoft.PowerToys --accept-source-agreements --disable-interactivity 2>&1
            if ($LASTEXITCODE -ne 0 -or (($installed -join "`n") -notmatch '(?i)Microsoft\.PowerToys')) {
                exit $installCode
            }
            Write-Host "[OK] Microsoft.PowerToys is already installed; no update was available." -ForegroundColor Green
        }
    } else {
        Write-Error '[ERR] winget not found; PowerToys was not installed.'
        exit 1
    }
}

Write-Host "[OK] 04-mac-feel completed." -ForegroundColor Green
