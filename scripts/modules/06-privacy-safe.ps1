<#
.SYNOPSIS
    Zero-side-effect HKCU privacy & ad-suggestion tightening with snapshot & -Restore support.
.DESCRIPTION
    Hard red line: NEVER touches Windows Firewall, network adapters, proxy/VPN,
    Clipboard history, Remote Desktop, or GPU/peripheral core services.
#>
[CmdletBinding()]
param(
    [string]$StateDir = (Join-Path $env:USERPROFILE '.better-ai-windows'),
    [switch]$Restore,
    [switch]$DryRun
)

$ErrorActionPreference = 'Stop'
$backupDir = Join-Path $StateDir 'backups\privacy-hkcu'
$snapshotFile = Join-Path $backupDir 'hkcu-snapshot.json'
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)

$targets = @(
    @{ Path = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo'; Name = 'Enabled'; Value = 0 },
    @{ Path = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager'; Name = 'SystemPaneSuggestionsEnabled'; Value = 0 },
    @{ Path = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager'; Name = 'SubscribedContent-338389Enabled'; Value = 0 },
    @{ Path = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager'; Name = 'SubscribedContent-310093Enabled'; Value = 0 },
    @{ Path = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Privacy'; Name = 'TailoredExperiencesWithDiagnosticDataEnabled'; Value = 0 },
    @{ Path = 'HKCU:\Software\Microsoft\InputPersonalization'; Name = 'RestrictImplicitTextCollection'; Value = 1 },
    @{ Path = 'HKCU:\Software\Microsoft\InputPersonalization'; Name = 'RestrictImplicitInkCollection'; Value = 1 },
    @{ Path = 'HKCU:\Software\Microsoft\InputPersonalization\TrainedDataStore'; Name = 'HarvestContacts'; Value = 0 }
)

if ($Restore) {
    if (-not (Test-Path $snapshotFile)) {
        Write-Warning "No HKCU privacy snapshot found at $snapshotFile"
        exit 1
    }
    if ($DryRun) {
        Write-Host "[DRY-RUN] Would restore HKCU privacy settings and task state from $snapshotFile." -ForegroundColor Yellow
        exit 0
    }
    $saved = [System.IO.File]::ReadAllText($snapshotFile, [System.Text.Encoding]::UTF8) | ConvertFrom-Json
    $regList = if ($saved.registry) { $saved.registry } else { $saved }
    foreach ($entry in $regList) {
        if ($entry.existed) {
            if (-not (Test-Path $entry.path)) { New-Item -Path $entry.path -Force | Out-Null }
            Set-ItemProperty -Path $entry.path -Name $entry.name -Value $entry.old_value -Type DWord
        } else {
            Remove-ItemProperty -Path $entry.path -Name $entry.name -ErrorAction SilentlyContinue
        }
    }
    if ($saved.soft_landing_state -and $saved.soft_landing_state -ne 'Disabled') {
        Enable-ScheduledTask -TaskName 'SoftLandingDeferralTask' -ErrorAction SilentlyContinue | Out-Null
    }
    Write-Host "[OK] Restored HKCU privacy settings and task state from snapshot." -ForegroundColor Green
    exit 0
}

Write-Host "[06-privacy-safe] Applying zero-side-effect HKCU privacy tightening..." -ForegroundColor Cyan
if ($DryRun) {
    foreach ($t in $targets) { Write-Host "[DRY-RUN] Would set $($t.Path)\$($t.Name) = $($t.Value)" -ForegroundColor Yellow }
    exit 0
}

if (-not (Test-Path $backupDir)) { New-Item -ItemType Directory -Path $backupDir -Force | Out-Null }
$softTask = Get-ScheduledTask -TaskName 'SoftLandingDeferralTask' -ErrorAction SilentlyContinue
if (-not (Test-Path $snapshotFile)) {
    $regSnap = @()
    foreach ($t in $targets) {
        $prop = Get-ItemProperty -Path $t.Path -Name $t.Name -ErrorAction SilentlyContinue
        $existed = ($null -ne $prop)
        $oldVal = if ($existed) { $prop.($t.Name) } else { $null }
        $regSnap += @{ path = $t.Path; name = $t.Name; existed = $existed; old_value = $oldVal }
    }
    $softState = if ($softTask) { [string]$softTask.State } else { '' }
    $payload = @{ registry = $regSnap; soft_landing_state = $softState }
    [System.IO.File]::WriteAllText($snapshotFile, (($payload | ConvertTo-Json -Depth 4) + "`n"), $utf8NoBom)
}

foreach ($t in $targets) {
    if (-not (Test-Path $t.Path)) { New-Item -Path $t.Path -Force | Out-Null }
    Set-ItemProperty -Path $t.Path -Name $t.Name -Value $t.Value -Type DWord
}

if ($softTask -and $softTask.State -ne 'Disabled') {
    Disable-ScheduledTask -TaskName 'SoftLandingDeferralTask' -ErrorAction SilentlyContinue | Out-Null
}

Write-Host "[OK] 06-privacy-safe completed (HKCU). Snapshot saved at $snapshotFile" -ForegroundColor Green
