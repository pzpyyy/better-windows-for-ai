<#
.SYNOPSIS
    Unlock Windows UTF-8 profiles (PS 5.1 & PS 7) and generate the aggregated admin unlock script.
.DESCRIPTION
    Idempotently appends a marked UTF-8 block into both PowerShell 7 and Windows PowerShell 5.1
    profiles with automatic backup and -Rollback support. Generates run-admin-unlock.ps1 for
    elevated actions (Developer Mode, Win32 Long Paths, Everything NTFS service + INI upgrade,
    and optional HKLM telemetry with real snapshot & -Restore). Never bypasses UAC.
#>
[CmdletBinding()]
param(
    [string]$StateDir = (Join-Path $env:USERPROFILE '.better-ai-windows'),
    [string]$ScoopDir = '',
    [switch]$IncludePrivacyHklm,
    [switch]$Rollback,
    [switch]$DryRun
)

$ErrorActionPreference = 'Stop'
$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$repoRoot = Split-Path -Parent (Split-Path -Parent $scriptDir)
$tplPath = Join-Path $repoRoot 'templates\pwsh-utf8-profile.ps1'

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

$backupRoot = Join-Path $StateDir 'backups\os-unlock'
$docsDir = [Environment]::GetFolderPath('MyDocuments')
$profileTargets = @(
    (Join-Path $docsDir 'PowerShell\Microsoft.PowerShell_profile.ps1'),
    (Join-Path $docsDir 'WindowsPowerShell\Microsoft.PowerShell_profile.ps1')
)

if ($Rollback) {
    if (-not (Test-Path $backupRoot)) {
        Write-Warning "No os-unlock backups found at $backupRoot"
        exit 1
    }
    $latest = Get-ChildItem -Path $backupRoot -Directory | Sort-Object Name | Select-Object -Last 1
    if (-not $latest) { Write-Warning "No backup folders found."; exit 1 }
    $manifestPath = Join-Path $latest.FullName 'manifest.json'
    $manifest = [System.IO.File]::ReadAllText($manifestPath, [System.Text.Encoding]::UTF8) | ConvertFrom-Json
    if ($DryRun) {
        Write-Host "[DRY-RUN] Would restore PowerShell profiles from $($latest.Name)." -ForegroundColor Yellow
        exit 0
    }
    foreach ($item in $manifest.entries) {
        if ($item.existed) {
            Copy-Item -Path (Join-Path $latest.FullName $item.backup_file) -Destination $item.target -Force
        } elseif (Test-Path $item.target) {
            Remove-Item -Path $item.target -Force
        }
    }
    Write-Host "[OK] Rolled back PowerShell profiles from $($latest.Name)." -ForegroundColor Green
    exit 0
}

$ScoopDir = Resolve-ScoopDir -Explicit $ScoopDir -StatePath $StateDir
$snippet = ([System.IO.File]::ReadAllText($tplPath, [System.Text.Encoding]::UTF8)).Trim()
$beginMarker = '# BEGIN:better-ai-windows'
$endMarker = '# END:better-ai-windows'
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$bdir = Join-Path $backupRoot $stamp
$manifestEntries = @()
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)

Write-Host "[03-os-unlock] Updating PowerShell 5.1 & 7 UTF-8 profiles..." -ForegroundColor Cyan
if ($DryRun) {
    foreach ($tp in $profileTargets) { Write-Host "[DRY-RUN] Would update $tp" -ForegroundColor Yellow }
    Write-Host "[DRY-RUN] Would generate $(Join-Path $StateDir 'run-admin-unlock.ps1')" -ForegroundColor Yellow
    exit 0
}

New-Item -ItemType Directory -Path $bdir -Force | Out-Null
$idx = 0
foreach ($tp in $profileTargets) {
    $idx += 1
    $existed = Test-Path $tp
    $existing = ''
    $bakName = ''
    if ($existed) {
        $bakName = "profile-$idx.bak"
        Copy-Item -Path $tp -Destination (Join-Path $bdir $bakName) -Force
        $existing = [System.IO.File]::ReadAllText($tp, [System.Text.Encoding]::UTF8)
    }

    $pattern = [regex]::Escape($beginMarker) + '[\s\S]*?' + [regex]::Escape($endMarker)
    if ($existing -match $pattern) {
        $evaluator = [System.Text.RegularExpressions.MatchEvaluator]{ param($m) $snippet }
        $updated = [regex]::Replace($existing, $pattern, $evaluator)
    } elseif ($existing) {
        $updated = $existing.TrimEnd() + "`r`n`r`n" + $snippet + "`r`n"
    } else {
        $updated = $snippet + "`r`n"
    }

    $parent = Split-Path -Parent $tp
    if (-not (Test-Path $parent)) { New-Item -ItemType Directory -Path $parent -Force | Out-Null }
    $utf8Bom = New-Object System.Text.UTF8Encoding($true)
    [System.IO.File]::WriteAllText($tp, $updated, $utf8Bom)
    $manifestEntries += @{ target = $tp; existed = $existed; backup_file = $bakName }
}

[System.IO.File]::WriteAllText(
    (Join-Path $bdir 'manifest.json'),
    ((@{ timestamp = $stamp; entries = $manifestEntries } | ConvertTo-Json -Depth 4) + "`n"),
    $utf8NoBom
)

# Generate aggregated elevated script (snapshots prior state to admin-snapshot.json, supports -WhatIf and -Restore)
$adminScriptPath = Join-Path $StateDir 'run-admin-unlock.ps1'
$evExePath = (Join-Path $ScoopDir 'apps\everything\current\Everything.exe') -replace "'", "''"
$evIniPath = (Join-Path $ScoopDir 'apps\everything\current\Everything.ini') -replace "'", "''"
$snapPathEsc = (Join-Path $StateDir 'backups\admin-snapshot.json') -replace "'", "''"
$privacyFlag = if ($IncludePrivacyHklm) { '$true' } else { '$false' }

$adminContent = @"
[CmdletBinding(SupportsShouldProcess = `$true)]
param(
    [switch]`$Restore
)
`$ErrorActionPreference = 'Continue'
`$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not `$isAdmin) {
    Write-Warning "Please run this script in an Administrator PowerShell window."
    exit 1
}

`$snapFile = '$snapPathEsc'
`$utf8NoBom = New-Object System.Text.UTF8Encoding(`$false)
`$regTargets = @(
    @{ Path = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock'; Name = 'AllowDevelopmentWithoutDevLicense'; Value = 1 },
    @{ Path = 'HKLM:\SYSTEM\CurrentControlSet\Control\FileSystem'; Name = 'LongPathsEnabled'; Value = 1 }
)
if ($privacyFlag) {
    `$regTargets += @(
        @{ Path = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\DataCollection'; Name = 'AllowTelemetry'; Value = 0 },
        @{ Path = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\DataCollection'; Name = 'DoNotShowFeedbackNotifications'; Value = 1 }
    )
}
`$svcTargets = if ($privacyFlag) { @('DiagTrack', 'dmwappushservice', 'lfsvc') } else { @() }
`$taskTargets = if ($privacyFlag) {
    @(
        @{ Path = '\Microsoft\Windows\Application Experience\'; Name = 'Microsoft Compatibility Appraiser' },
        @{ Path = '\Microsoft\Windows\Application Experience\'; Name = 'MareBackup' },
        @{ Path = '\Microsoft\Windows\Application Experience\'; Name = 'PcaPatchDbTask' },
        @{ Path = '\Microsoft\Windows\Application Experience\'; Name = 'StartupAppTask' },
        @{ Path = '\Microsoft\Windows\Customer Experience Improvement Program\'; Name = 'Consolidator' },
        @{ Path = '\Microsoft\Windows\Customer Experience Improvement Program\'; Name = 'UsbCeip' },
        @{ Path = '\Microsoft\Windows\Feedback\Siuf\'; Name = 'DmClient' },
        @{ Path = '\Microsoft\Windows\Feedback\Siuf\'; Name = 'DmClientOnScenarioDownload' }
    )
} else { @() }

if (`$Restore) {
    if (-not (Test-Path `$snapFile)) {
        Write-Warning "No admin snapshot found at `$snapFile"
        exit 1
    }
    `$saved = [System.IO.File]::ReadAllText(`$snapFile, [System.Text.Encoding]::UTF8) | ConvertFrom-Json
    foreach (`$r in `$saved.registry) {
        if (`$PSCmdlet.ShouldProcess("`$(`$r.path)\`$(`$r.name)", 'Restore Registry')) {
            if (`$r.existed) {
                New-Item -Path `$r.path -Force | Out-Null
                Set-ItemProperty -Path `$r.path -Name `$r.name -Value `$r.old_value -Type DWord
            } else {
                Remove-ItemProperty -Path `$r.path -Name `$r.name -ErrorAction SilentlyContinue
            }
        }
    }
    foreach (`$s in `$saved.services) {
        if (`$PSCmdlet.ShouldProcess(`$s.name, "Restore StartupType=`$(`$s.start_type)")) {
            Set-Service -Name `$s.name -StartupType `$s.start_type -ErrorAction SilentlyContinue
        }
    }
    foreach (`$t in `$saved.tasks) {
        if (`$t.state -ne 'Disabled' -and `$PSCmdlet.ShouldProcess("`$(`$t.path)`$(`$t.name)", 'Enable-ScheduledTask')) {
            Enable-ScheduledTask -TaskPath `$t.path -TaskName `$t.name -ErrorAction SilentlyContinue | Out-Null
        }
    }
    Write-Host "[OK] Restored elevated settings from snapshot." -ForegroundColor Green
    exit 0
}

# Incrementally merge baseline snapshot per item (never overwrites earliest baseline, always records newly added phased items)
`$snapDir = Split-Path -Parent `$snapFile
if (-not (Test-Path `$snapDir)) { New-Item -ItemType Directory -Path `$snapDir -Force | Out-Null }
`$regSnap = New-Object System.Collections.Generic.List[object]
`$svcSnap = New-Object System.Collections.Generic.List[object]
`$taskSnap = New-Object System.Collections.Generic.List[object]
`$seenReg = @{}
`$seenSvc = @{}
`$seenTask = @{}
`$snapDirty = -not (Test-Path `$snapFile)

if (Test-Path `$snapFile) {
    try {
        `$existingSnap = [System.IO.File]::ReadAllText(`$snapFile, [System.Text.Encoding]::UTF8) | ConvertFrom-Json
        foreach (`$item in @(`$existingSnap.registry)) {
            if (`$null -ne `$item -and `$item.path -and `$item.name) {
                `$k = ("`$(`$item.path)|`$(`$item.name)").ToLowerInvariant()
                if (-not `$seenReg.ContainsKey(`$k)) { `$seenReg[`$k] = `$true; `$regSnap.Add(`$item) }
            }
        }
        foreach (`$item in @(`$existingSnap.services)) {
            if (`$null -ne `$item -and `$item.name) {
                `$k = ([string]`$item.name).ToLowerInvariant()
                if (-not `$seenSvc.ContainsKey(`$k)) { `$seenSvc[`$k] = `$true; `$svcSnap.Add(`$item) }
            }
        }
        foreach (`$item in @(`$existingSnap.tasks)) {
            if (`$null -ne `$item -and `$item.path -and `$item.name) {
                `$k = ("`$(`$item.path)|`$(`$item.name)").ToLowerInvariant()
                if (-not `$seenTask.ContainsKey(`$k)) { `$seenTask[`$k] = `$true; `$taskSnap.Add(`$item) }
            }
        }
    } catch {
        Write-Warning "Failed to parse existing snapshot `$snapFile; preserving by creating fresh entries."
        `$snapDirty = `$true
    }
}

foreach (`$r in `$regTargets) {
    `$k = ("`$(`$r.Path)|`$(`$r.Name)").ToLowerInvariant()
    if (-not `$seenReg.ContainsKey(`$k)) {
        `$p = Get-ItemProperty -Path `$r.Path -Name `$r.Name -ErrorAction SilentlyContinue
        `$ex = (`$null -ne `$p)
        `$ov = if (`$ex) { `$p.(`$r.Name) } else { `$null }
        `$regSnap.Add(@{ path = `$r.Path; name = `$r.Name; existed = `$ex; old_value = `$ov })
        `$seenReg[`$k] = `$true
        `$snapDirty = `$true
    }
}
foreach (`$sn in `$svcTargets) {
    `$k = ([string]`$sn).ToLowerInvariant()
    if (-not `$seenSvc.ContainsKey(`$k)) {
        `$sv = Get-Service -Name `$sn -ErrorAction SilentlyContinue
        if (`$sv) {
            `$svcSnap.Add(@{ name = `$sn; start_type = [string]`$sv.StartType })
            `$seenSvc[`$k] = `$true
            `$snapDirty = `$true
        }
    }
}
foreach (`$tk in `$taskTargets) {
    `$k = ("`$(`$tk.Path)|`$(`$tk.Name)").ToLowerInvariant()
    if (-not `$seenTask.ContainsKey(`$k)) {
        `$gt = Get-ScheduledTask -TaskPath `$tk.Path -TaskName `$tk.Name -ErrorAction SilentlyContinue
        if (`$gt) {
            `$taskSnap.Add(@{ path = `$tk.Path; name = `$tk.Name; state = [string]`$gt.State })
            `$seenTask[`$k] = `$true
            `$snapDirty = `$true
        }
    }
}
if (`$snapDirty -and `$PSCmdlet.ShouldProcess(`$snapFile, 'Merge baseline admin snapshot')) {
    `$payload = @{ registry = @(`$regSnap); services = @(`$svcSnap); tasks = @(`$taskSnap) } | ConvertTo-Json -Depth 5
    [System.IO.File]::WriteAllText(`$snapFile, (`$payload + "`n"), `$utf8NoBom)
}

foreach (`$r in `$regTargets) {
    if (`$PSCmdlet.ShouldProcess("`$(`$r.Path)\`$(`$r.Name)", "Set DWORD = `$(`$r.Value)")) {
        New-Item -Path `$r.Path -Force | Out-Null
        Set-ItemProperty -Path `$r.Path -Name `$r.Name -Value `$r.Value -Type DWord
        Write-Host "[OK] `$(`$r.Path)\`$(`$r.Name) = `$(`$r.Value)" -ForegroundColor Green
    }
}

foreach (`$sn in `$svcTargets) {
    `$sv = Get-Service -Name `$sn -ErrorAction SilentlyContinue
    if (`$sv -and `$PSCmdlet.ShouldProcess(`$sn, 'Stop & Disable telemetry service')) {
        Stop-Service -Name `$sn -Force -ErrorAction SilentlyContinue
        Set-Service -Name `$sn -StartupType Disabled -ErrorAction SilentlyContinue
    }
}

foreach (`$tk in `$taskTargets) {
    `$gt = Get-ScheduledTask -TaskPath `$tk.Path -TaskName `$tk.Name -ErrorAction SilentlyContinue
    if (`$gt -and `$gt.State -ne 'Disabled' -and `$PSCmdlet.ShouldProcess("`$(`$tk.Path)`$(`$tk.Name)", 'Disable-ScheduledTask')) {
        Disable-ScheduledTask -TaskPath `$tk.Path -TaskName `$tk.Name -ErrorAction SilentlyContinue | Out-Null
    }
}

function Update-EverythingIni([string]`$IniPath, [System.Collections.IDictionary]`$Updates) {
    `$lines = New-Object System.Collections.Generic.List[string]
    if (Test-Path `$IniPath) {
        `$raw = [System.IO.File]::ReadAllText(`$IniPath, [System.Text.Encoding]::UTF8)
        foreach (`$ln in (`$raw -split "\r?\n")) { `$lines.Add(`$ln) }
        while (`$lines.Count -gt 0 -and `$lines[`$lines.Count - 1] -eq '') {
            `$lines.RemoveAt(`$lines.Count - 1)
        }
    }
    `$secStart = -1
    for (`$i = 0; `$i -lt `$lines.Count; `$i++) {
        if (`$lines[`$i].Trim() -ieq '[Everything]') { `$secStart = `$i; break }
    }
    if (`$secStart -lt 0) {
        `$lines.Insert(0, '[Everything]')
        `$secStart = 0
    }
    `$secEnd = `$lines.Count
    for (`$i = `$secStart + 1; `$i -lt `$lines.Count; `$i++) {
        if (`$lines[`$i].Trim() -match '^\[.+\]`$') { `$secEnd = `$i; break }
    }
    foreach (`$key in `$Updates.Keys) {
        `$val = [string]`$Updates[`$key]
        `$prefix = "`$key="
        `$replaced = `$false
        for (`$i = `$secStart + 1; `$i -lt `$secEnd; `$i++) {
            if (`$lines[`$i].StartsWith(`$prefix, [System.StringComparison]::OrdinalIgnoreCase)) {
                `$lines[`$i] = "`$key=`$val"
                `$replaced = `$true
                break
            }
        }
        if (-not `$replaced) {
            `$lines.Insert(`$secEnd, "`$key=`$val")
            `$secEnd += 1
        }
    }
    [System.IO.File]::WriteAllText(`$IniPath, ((`$lines -join "`r`n") + "`r`n"), `$utf8NoBom)
}

`$evExe = '$evExePath'
`$evIni = '$evIniPath'
if (Test-Path `$evExe) {
    `$svc = Get-Service -Name 'Everything' -ErrorAction SilentlyContinue
    if (-not `$svc -and `$PSCmdlet.ShouldProcess(`$evExe, 'Install Everything NTFS Service')) {
        & `$evExe -install-service
        Start-Sleep -Seconds 2
    }
    if (`$PSCmdlet.ShouldProcess('Everything', 'Upsert INI to NTFS mode & Start-Service')) {
        if (Get-Process -Name 'Everything' -ErrorAction SilentlyContinue) {
            & `$evExe -exit
            Start-Sleep -Seconds 2
        }
        if (`$svc -and `$svc.Status -eq 'Running') {
            Stop-Service -Name 'Everything' -Force -ErrorAction SilentlyContinue
        }
        if (Test-Path `$evIni) {
            `$evBakDir = Join-Path (Split-Path -Parent `$snapFile) 'everything'
            New-Item -ItemType Directory -Path `$evBakDir -Force | Out-Null
            Copy-Item -Path `$evIni -Destination (Join-Path `$evBakDir ("Everything-admin-" + (Get-Date -Format 'yyyyMMdd-HHmmss') + '.ini.bak')) -Force
        }
        # Upsert NTFS keys BEFORE starting service so user preferences stay intact
        `$ntfsKeys = [ordered]@{
            'run_as_admin'                   = '0'
            'allow_admin_options'            = '0'
            'auto_include_fixed_volumes'     = '1'
            'auto_include_removable_volumes' = '0'
            'auto_include_fixed_refs_volumes' = '1'
        }
        Update-EverythingIni -IniPath `$evIni -Updates `$ntfsKeys
        Start-Service -Name 'Everything' -ErrorAction SilentlyContinue
        Start-Process -FilePath `$evExe -ArgumentList '-startup' -WindowStyle Hidden
        Write-Host "[OK] Everything NTFS real-time service and volume indexing ready." -ForegroundColor Green
    }
}

Write-Host "[DONE] Better AI Windows elevated unlock complete. Firewall/network/proxy/RDP untouched." -ForegroundColor Cyan
"@

$utf8BomOut = New-Object System.Text.UTF8Encoding($true)
[System.IO.File]::WriteAllText($adminScriptPath, $adminContent, $utf8BomOut)
Write-Host "[OK] 03-os-unlock completed. Elevated script generated at: $adminScriptPath" -ForegroundColor Green
