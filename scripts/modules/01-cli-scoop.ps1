<#
.SYNOPSIS
    Install Scoop (user-space, zero-UAC) and the Golden Agent CLI suite.
.DESCRIPTION
    Dual-compatible with Windows PowerShell 5.1 and PowerShell 7.
    Installs Scoop to -ScoopDir (default: largest non-C fixed drive <Drive>:\50_APPS\scoop,
    or %USERPROFILE%\scoop on single-C-drive machines) and installs rg, fd, jq, fzf, bat, 7zip.
#>
[CmdletBinding()]
param(
    [string]$ScoopDir = '',
    [string[]]$Packages = @('main/ripgrep', 'main/fd', 'main/jq', 'main/fzf', 'main/bat', 'main/7zip'),
    [string]$StateDir = (Join-Path $env:USERPROFILE '.better-ai-windows'),
    [switch]$DryRun
)

$ErrorActionPreference = 'Stop'

function Resolve-DefaultScoopDir {
    $fixedDrives = Get-CimInstance Win32_LogicalDisk -Filter "DriveType=3" -ErrorAction SilentlyContinue |
        Where-Object { $_.DeviceID -ne 'C:' } |
        Sort-Object FreeSpace -Descending
    if ($fixedDrives) {
        $best = @($fixedDrives)[0].DeviceID
        return "$best\50_APPS\scoop"
    }
    return (Join-Path $env:USERPROFILE 'scoop')
}

if (-not $ScoopDir) {
    $regScoop = [Environment]::GetEnvironmentVariable('SCOOP', 'User')
    if ($env:SCOOP) {
        $ScoopDir = $env:SCOOP
    } elseif ($regScoop) {
        $ScoopDir = $regScoop
    } else {
        $ScoopDir = Resolve-DefaultScoopDir
    }
}

Write-Host "[01-cli-scoop] Target ScoopDir: $ScoopDir" -ForegroundColor Cyan
Write-Host "[01-cli-scoop] Packages: $($Packages -join ', ')" -ForegroundColor Cyan

if ($DryRun) {
    Write-Host "[DRY-RUN] Would set SCOOP=$ScoopDir, non-interactive pager env vars, install Scoop, and install packages." -ForegroundColor Yellow
    exit 0
}

[Environment]::SetEnvironmentVariable('SCOOP', $ScoopDir, 'User')
[Environment]::SetEnvironmentVariable('PYTHONUTF8', '1', 'User')
[Environment]::SetEnvironmentVariable('BAT_PAGING', 'never', 'User')
[Environment]::SetEnvironmentVariable('GIT_PAGER', 'cat', 'User')
[Environment]::SetEnvironmentVariable('PAGER', 'cat', 'User')
$env:SCOOP = $ScoopDir

$scoopShim = Join-Path $ScoopDir 'shims\scoop.ps1'
if (-not (Test-Path $scoopShim)) {
    Write-Host "[01-cli-scoop] Installing Scoop to $ScoopDir ..." -ForegroundColor Green
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    $isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
        [Security.Principal.WindowsBuiltInRole]::Administrator
    )
    $tmpInstaller = Join-Path $env:TEMP 'better-ai-windows-scoop-install.ps1'
    Invoke-RestMethod -Uri 'https://get.scoop.sh' -TimeoutSec 30 -OutFile $tmpInstaller
    try {
        if ($isAdmin) {
            & $tmpInstaller -RunAsAdmin -ScoopDir $ScoopDir
        } else {
            & $tmpInstaller -ScoopDir $ScoopDir
        }
    } finally {
        Remove-Item -Path $tmpInstaller -Force -ErrorAction SilentlyContinue
    }
} else {
    Write-Host "[01-cli-scoop] Scoop already installed at $ScoopDir" -ForegroundColor DarkGray
}

$shimsDir = Join-Path $ScoopDir 'shims'
if (($env:PATH -split ';') -notcontains $shimsDir) {
    $env:PATH = "$shimsDir;$env:PATH"
}

if (-not (Test-Path -LiteralPath $scoopShim -PathType Leaf)) {
    throw "Scoop installation did not create $scoopShim"
}

if (-not (Test-Path $StateDir)) { New-Item -ItemType Directory -Path $StateDir -Force | Out-Null }
$cfgPath = Join-Path $StateDir 'config.json'
$cfg = @{}
if (Test-Path $cfgPath) {
    try {
        $raw = [System.IO.File]::ReadAllText($cfgPath, [System.Text.Encoding]::UTF8) | ConvertFrom-Json
        foreach ($prop in $raw.PSObject.Properties) { $cfg[$prop.Name] = $prop.Value }
    } catch {}
}
$cfg['scoop_dir'] = $ScoopDir
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)
[System.IO.File]::WriteAllText($cfgPath, (($cfg | ConvertTo-Json -Depth 4) + "`n"), $utf8NoBom)

& $scoopShim config aria2-enabled false | Out-Null
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
if ($Packages -match '^extras/') {
    $buckets = & $scoopShim bucket list
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    if (-not ($buckets -match '^extras\s')) {
        & $scoopShim bucket add extras
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    }
}

foreach ($pkg in $Packages) {
    Write-Host "[01-cli-scoop] Ensuring $pkg ..." -ForegroundColor Green
    & $scoopShim install $pkg
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

Write-Host "[OK] 01-cli-scoop completed." -ForegroundColor Green
