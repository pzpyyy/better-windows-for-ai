<#
.SYNOPSIS
    Install Everything + es CLI for millisecond whole-PC search.
.DESCRIPTION
    Installs extras/everything and main/everything-cli via Scoop.
    Resolves ScoopDir across env, User registry hive, and config.json.
    If elevated, installs the Everything NTFS service for true USN indexing.
    If non-elevated, configures safe zero-UAC folder indexing (BOM-less INI) as immediate fallback.
#>
[CmdletBinding()]
param(
    [string]$ScoopDir = '',
    [string]$StateDir = (Join-Path $env:USERPROFILE '.better-ai-windows'),
    [switch]$Autostart,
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

function Find-ExistingEverything([string]$ScoopRoot) {
    $scoopAppsPrefix = (Join-Path $ScoopRoot 'apps\everything').ToLowerInvariant()
    $candidates = New-Object System.Collections.Generic.List[string]

    foreach ($procName in @('Everything', 'Everything64')) {
        try {
            $procs = Get-Process -Name $procName -ErrorAction SilentlyContinue
            foreach ($p in $procs) {
                if ($p.Path -and (Test-Path $p.Path)) { $candidates.Add($p.Path) }
            }
        } catch {}
    }

    foreach ($svcName in @('Everything (1.5a)', 'Everything')) {
        $regPath = "HKLM:\SYSTEM\CurrentControlSet\Services\$svcName"
        if (Test-Path $regPath) {
            try {
                $img = [string](Get-ItemProperty -Path $regPath -Name 'ImagePath' -ErrorAction SilentlyContinue).ImagePath
                if ($img -match '"([^"]+?Everything[^"]*?\.exe)"' -or $img -match '^(\S+?Everything\S*?\.exe)') {
                    $exe = $Matches[1]
                    if (Test-Path $exe) { $candidates.Add($exe) }
                }
            } catch {}
        }
    }

    foreach ($known in @(
        (Join-Path $env:ProgramFiles 'Everything 1.5a\Everything64.exe'),
        (Join-Path $env:ProgramFiles 'Everything 1.5a\Everything.exe'),
        (Join-Path $env:ProgramFiles 'Everything\Everything.exe'),
        (Join-Path ${env:ProgramFiles(x86)} 'Everything\Everything.exe')
    )) {
        if ($known -and (Test-Path $known)) { $candidates.Add($known) }
    }

    foreach ($exe in $candidates) {
        $low = $exe.ToLowerInvariant()
        $isScoop = $low.StartsWith($scoopAppsPrefix)
        $is15 = ($low -like '*1.5*') -or ($low -like '*everything64.exe')
        if (-not $isScoop) {
            return @{ found = $true; exe = $exe; is_scoop = $false; is_15 = $is15 }
        }
    }
    return @{ found = $false; exe = ''; is_scoop = $false; is_15 = $false }
}

function Update-EverythingIni([string]$IniPath, [System.Collections.IDictionary]$Updates) {
    $utf8NoBom = New-Object System.Text.UTF8Encoding($false)
    $lines = New-Object System.Collections.Generic.List[string]
    if (Test-Path $IniPath) {
        $raw = [System.IO.File]::ReadAllText($IniPath, [System.Text.Encoding]::UTF8)
        foreach ($ln in ($raw -split "\r?\n")) { $lines.Add($ln) }
        while ($lines.Count -gt 0 -and $lines[$lines.Count - 1] -eq '') {
            $lines.RemoveAt($lines.Count - 1)
        }
    }

    $secStart = -1
    for ($i = 0; $i -lt $lines.Count; $i++) {
        if ($lines[$i].Trim() -ieq '[Everything]') { $secStart = $i; break }
    }
    if ($secStart -lt 0) {
        $lines.Insert(0, '[Everything]')
        $secStart = 0
    }
    $secEnd = $lines.Count
    for ($i = $secStart + 1; $i -lt $lines.Count; $i++) {
        if ($lines[$i].Trim() -match '^\[.+\]$') { $secEnd = $i; break }
    }

    foreach ($key in $Updates.Keys) {
        $val = [string]$Updates[$key]
        $prefix = "$key="
        $replaced = $false
        for ($i = $secStart + 1; $i -lt $secEnd; $i++) {
            if ($lines[$i].StartsWith($prefix, [System.StringComparison]::OrdinalIgnoreCase)) {
                $lines[$i] = "$key=$val"
                $replaced = $true
                break
            }
        }
        if (-not $replaced) {
            $lines.Insert($secEnd, "$key=$val")
            $secEnd += 1
        }
    }

    $parent = Split-Path -Parent $IniPath
    if ($parent -and -not (Test-Path $parent)) {
        New-Item -ItemType Directory -Path $parent -Force | Out-Null
    }
    [System.IO.File]::WriteAllText($IniPath, (($lines -join "`r`n") + "`r`n"), $utf8NoBom)
}

$ScoopDir = Resolve-ScoopDir -Explicit $ScoopDir -StatePath $StateDir
$shimsDir = Join-Path $ScoopDir 'shims'
if ((Test-Path $shimsDir) -and (($env:PATH -split ';') -notcontains $shimsDir)) {
    $env:PATH = "$shimsDir;$env:PATH"
}

$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator
)
$existingEv = Find-ExistingEverything -ScoopRoot $ScoopDir

Write-Host "[02-search-everything] ScoopDir=$ScoopDir | Elevated=$isAdmin | ExistingNonScoop=$($existingEv.found)" -ForegroundColor Cyan
if ($Restore) {
    $runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
    if ($DryRun) {
        Write-Host "[DRY-RUN] Would remove HKCU Run value 'Everything_BetterAIWin' (installed Everything stays intact)." -ForegroundColor Yellow
        exit 0
    }
    if (Test-Path $runKey) {
        Remove-ItemProperty -Path $runKey -Name 'Everything_BetterAIWin' -ErrorAction SilentlyContinue
    }
    Write-Host "[OK] Removed Everything autostart entry 'Everything_BetterAIWin' (app itself left installed)." -ForegroundColor Green
    exit 0
}
if ($DryRun) {
    if ($existingEv.found) {
        Write-Host "[DRY-RUN] Detected existing Everything ($($existingEv.exe)). Would reuse it, install main/everything-cli (es) if missing, and probe IPC." -ForegroundColor Yellow
    } else {
        Write-Host "[DRY-RUN] Would install extras/everything & main/everything-cli, upsert Everything.ini keys, and launch Everything." -ForegroundColor Yellow
    }
    exit 0
}

if ($existingEv.found) {
    Write-Host "[INFO] Detected existing Everything installation: $($existingEv.exe) — reusing it (skipping Scoop extras/everything to avoid version/service conflict)." -ForegroundColor Yellow
    if (-not (Get-Command es -ErrorAction SilentlyContinue)) {
        & scoop install main/everything-cli
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    } else {
        Write-Host "[OK] es CLI already available on PATH." -ForegroundColor Green
    }
    $esCmd = Get-Command es -ErrorAction SilentlyContinue
    if (-not $esCmd) {
        Write-Error '[ERR] Everything CLI install completed but es is not available on PATH.'
        exit 1
    }
    if (-not (Get-Process -Name 'Everything' -ErrorAction SilentlyContinue)) {
        Start-Process -FilePath $existingEv.exe -ArgumentList '-startup' -WindowStyle Hidden
        Start-Sleep -Seconds 2
    }
    $probeOut = & $esCmd.Source -get-result-count 2>&1
    if ($LASTEXITCODE -eq 0 -and ($probeOut -match '^\d+$')) {
        Write-Host "[OK] Verified Everything IPC ready ($probeOut indexed items)." -ForegroundColor Green
    } elseif ($existingEv.is_15) {
        Write-Host "[WARN] es IPC probe failed against Everything 1.5. Either pass '-instance 1.5a' or disable alpha_instance in Everything 1.5." -ForegroundColor Yellow
    } else {
        Write-Host "[WARN] es IPC probe did not respond ($probeOut). Ensure Everything tray client is running." -ForegroundColor Yellow
    }
    Write-Host "[OK] 02-search-everything completed (reused existing Everything)." -ForegroundColor Green
    exit 0
}

$buckets = & scoop bucket list 2>$null
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
if (-not ($buckets -match 'extras')) {
    & scoop bucket add extras
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}
& scoop install extras/everything main/everything-cli
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$evDir = Join-Path $ScoopDir 'apps\everything\current'
$evExe = Join-Path $evDir 'Everything.exe'
$evIni = Join-Path $evDir 'Everything.ini'
if (-not (Test-Path -LiteralPath $evExe -PathType Leaf)) {
    Write-Error "[ERR] Everything install did not create $evExe"
    exit 1
}

# Stop running Everything before updating INI so it does not overwrite our config on exit
if (Get-Process -Name 'Everything' -ErrorAction SilentlyContinue) {
    & $evExe -exit
    Start-Sleep -Seconds 2
}
if (Test-Path $evIni) {
    $bakDir = Join-Path $StateDir 'backups\everything'
    New-Item -ItemType Directory -Path $bakDir -Force | Out-Null
    Copy-Item -Path $evIni -Destination (Join-Path $bakDir ("Everything-" + (Get-Date -Format 'yyyyMMdd-HHmmss') + '.ini.bak')) -Force
}

if ($isAdmin) {
    $svc = Get-Service -Name 'Everything' -ErrorAction SilentlyContinue
    if (-not $svc) {
        & $evExe -install-service
        Start-Sleep -Seconds 2
    } elseif ($svc.Status -eq 'Running') {
        Stop-Service -Name 'Everything' -Force -ErrorAction SilentlyContinue
    }
    # Upsert INI keys BEFORE starting the service so user preferences are preserved and not clobbered on exit
    $adminKeys = [ordered]@{
        'run_as_admin'                   = '0'
        'allow_admin_options'            = '0'
        'auto_include_fixed_volumes'     = '1'
        'auto_include_removable_volumes' = '0'
        'auto_include_fixed_refs_volumes' = '1'
    }
    Update-EverythingIni -IniPath $evIni -Updates $adminKeys
    Start-Service -Name 'Everything' -ErrorAction SilentlyContinue
    Write-Host "[OK] Registered Everything NTFS service (full USN real-time index)." -ForegroundColor Green
} else {
    $folders = @($env:USERPROFILE)
    $extraDrives = Get-CimInstance Win32_LogicalDisk -Filter "DriveType=3" -ErrorAction SilentlyContinue |
        Where-Object { $_.DeviceID -ne 'C:' }
    foreach ($d in $extraDrives) { $folders += ($d.DeviceID + '\') }
    $quoted = ($folders | ForEach-Object { '"' + $_ + '"' }) -join ','
    $ones = (($folders | ForEach-Object { '1' }) -join ',')
    $folderKeys = [ordered]@{
        'run_as_admin'                   = '0'
        'allow_admin_options'            = '0'
        'auto_include_fixed_volumes'     = '0'
        'auto_include_removable_volumes' = '0'
        'auto_include_fixed_refs_volumes' = '0'
        'folders'                        = $quoted
        'folder_subfolders'              = $ones
        'folder_monitor_changes'         = $ones
        'folder_update_types'            = $ones
    }
    Update-EverythingIni -IniPath $evIni -Updates $folderKeys
    Write-Host "[INFO] Non-admin mode: configured zero-UAC folder indexing ($($folders -join ', '))." -ForegroundColor Yellow
    Write-Host "[INFO] Run run-admin-unlock.ps1 elevated later to upgrade to full NTFS service." -ForegroundColor Yellow
}

if ($Autostart) {
    $runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
    Set-ItemProperty -Path $runKey -Name 'Everything_BetterAIWin' -Value "`"$evExe`" -startup"
}

Start-Process -FilePath $evExe -ArgumentList '-startup' -WindowStyle Hidden
Write-Host "[OK] 02-search-everything completed." -ForegroundColor Green
