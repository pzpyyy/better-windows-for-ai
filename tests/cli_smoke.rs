//! Integration checks on the built `baw` binary and repository integrity (PowerShell BOM/AST, docs consistency, red lines).
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn baw() -> Command {
    Command::new(env!("CARGO_BIN_EXE_baw"))
}

fn tmp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("baw-it-{}-{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

const PS_FILES: [&str; 7] = [
    "bootstrap.ps1",
    "templates/pwsh-utf8-profile.ps1",
    "scripts/modules/01-cli-scoop.ps1",
    "scripts/modules/02-search-everything.ps1",
    "scripts/modules/03-os-unlock.ps1",
    "scripts/modules/04-mac-feel.ps1",
    "scripts/modules/06-privacy-safe.ps1",
];

#[test]
fn version_flag_prints_version() {
    let out = baw().arg("--version").output().unwrap();
    assert!(out.status.success());
    let s = String::from_utf8_lossy(&out.stdout);
    assert!(s.trim().starts_with("baw 1.1.1"), "got: {s}");
}

#[test]
fn privacy_gate_passes_on_this_repo() {
    let out = baw().args(["privacy-gate", "--repo"]).arg(repo_root()).output().unwrap();
    let s = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "privacy gate failed:\n{s}");
    assert!(s.contains("0 findings"), "unexpected output: {s}");
}

#[test]
fn powershell_scripts_have_utf8_bom_and_no_ps7_only_operator() {
    let root = repo_root();
    for rel in PS_FILES {
        let p = root.join(rel);
        assert!(p.is_file(), "missing PowerShell file: {rel}");
        let raw = fs::read(&p).unwrap();
        assert!(raw.starts_with(&[0xEF, 0xBB, 0xBF]), "{rel} must keep UTF-8 BOM for PS 5.1");
        let text = String::from_utf8_lossy(&raw).to_string();
        assert!(!text.contains("??"), "{rel} must not use PS7-only ?? operator");
    }
}

#[test]
fn powershell_scripts_parse_cleanly_under_windows_powershell() {
    let root = repo_root();
    let mut cmd = String::from("$bad=0; ");
    for rel in PS_FILES {
        let p = root.join(rel).to_string_lossy().replace('\'', "''");
        cmd.push_str(&format!("$e=$null; [System.Management.Automation.Language.Parser]::ParseFile('{p}',[ref]$null,[ref]$e)|Out-Null; if($e.Count -gt 0){{ $e | ForEach-Object {{ Write-Output ('{p}: ' + $_.Message) }}; $bad=1 }}; "));
    }
    cmd.push_str("exit $bad");
    let out = Command::new("powershell.exe").args(["-NoProfile", "-Command", &cmd]).output().unwrap();
    assert!(out.status.success(), "PowerShell parse errors:\n{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
}

#[test]
fn python_helpers_are_gone_and_docs_agree_on_version() {
    let root = repo_root();
    for rel in ["scripts/doctor.py", "scripts/privacy-gate.py", "scripts/modules/05-zone-tree.py", "scripts/modules/07-agent-sync.py"] {
        assert!(!root.join(rel).exists(), "python script should be removed: {rel}");
    }
    let plugin: serde_json::Value = serde_json::from_str(&fs::read_to_string(root.join(".claude-plugin/plugin.json")).unwrap()).unwrap();
    assert_eq!(plugin["version"], "1.1.1");
    assert_eq!(plugin["homepage"], "https://github.com/pzpyyy/better-windows-for-ai");
    assert_eq!(plugin["repository"], "https://github.com/pzpyyy/better-windows-for-ai");
    assert_eq!(plugin["name"], "better-ai-windows");
    let cargo = fs::read_to_string(root.join("Cargo.toml")).unwrap();
    assert!(cargo.contains("version = \"1.1.1\""));
    for rel in [
        "README.md",
        "README.en.md",
        "bootstrap.ps1",
        "scripts/modules/02-search-everything.ps1",
        "scripts/modules/04-mac-feel.ps1",
    ] {
        let text = fs::read_to_string(root.join(rel)).unwrap();
        if ["README.md", "README.en.md", "bootstrap.ps1"].contains(&rel) {
            assert!(
                text.contains("https://github.com/pzpyyy/better-windows-for-ai"),
                "{rel} must point to the maintained repository"
            );
        }
    }
    for rel in [
        "scripts/modules/01-cli-scoop.ps1",
        "scripts/modules/02-search-everything.ps1",
        "scripts/modules/04-mac-feel.ps1",
    ] {
        let text = fs::read_to_string(root.join(rel)).unwrap();
        assert!(
            text.contains("if ($LASTEXITCODE -ne 0)"),
            "{rel} must propagate native package-manager failures"
        );
    }
    let mac_feel = fs::read_to_string(root.join("scripts/modules/04-mac-feel.ps1")).unwrap();
    assert!(
        mac_feel.contains("winget list --id Microsoft.PowerToys"),
        "PowerToys setup must accept an already-installed package when no update is available"
    );
    for rel in ["SKILL.md", "README.md", "README.en.md", "skills/better-ai-windows/SKILL.md"] {
        let text = fs::read_to_string(root.join(rel)).unwrap();
        assert!(!text.contains("doctor.py"), "{rel} still references doctor.py");
        assert!(!text.contains("privacy-gate.py"), "{rel} still references privacy-gate.py");
    }
}

#[test]
fn skill_mirror_ci_template_and_credits_stay_consistent() {
    let root = repo_root();
    let skill = fs::read_to_string(root.join("SKILL.md")).unwrap();
    let nested = fs::read_to_string(root.join("skills/better-ai-windows/SKILL.md")).unwrap();
    assert_eq!(skill, nested, "skills/better-ai-windows/SKILL.md must mirror root SKILL.md");
    assert!(skill.contains("name: better-ai-windows"));
    assert!(skill.contains("baw doctor --save-before") && skill.contains("baw agent-sync sync") && skill.contains("baw zone"));
    for rel in ["bootstrap.ps1", "scripts/modules/01-cli-scoop.ps1", "scripts/modules/02-search-everything.ps1", "scripts/modules/03-os-unlock.ps1", "scripts/modules/04-mac-feel.ps1", "scripts/modules/06-privacy-safe.ps1"] {
        assert!(root.join(rel).is_file(), "referenced module missing: {rel}");
    }
    let ci = fs::read_to_string(root.join(".github/workflows/ci.yml")).unwrap();
    let ci_tpl = fs::read_to_string(root.join("templates/github-actions-ci.yml")).unwrap();
    assert_eq!(ci, ci_tpl, "templates/github-actions-ci.yml must match the active workflow");
    assert!(ci.contains("cargo test") && ci.contains("privacy-gate"), "CI must run cargo test + privacy gate");
    for doc in ["README.md", "README.en.md"] {
        let t = fs::read_to_string(root.join(doc)).unwrap();
        for credit in ["Hanqing", "Gemini", "DeepSeek"] {
            assert!(t.contains(credit), "{doc} must credit {credit}");
        }
    }
}

#[test]
fn powershell_modules_keep_red_lines_and_reversible_switches() {
    let root = repo_root();
    let priv_txt = fs::read_to_string(root.join("scripts/modules/06-privacy-safe.ps1")).unwrap();
    for forbidden in ["Set-NetFirewallProfile", "NetFirewallRule", "Set-NetIP", "ProxyServer", "TermService"] {
        assert!(!priv_txt.contains(forbidden), "forbidden network/firewall/RDP token found in 06-privacy-safe.ps1: {forbidden}");
    }
    let ev_txt = fs::read_to_string(root.join("scripts/modules/02-search-everything.ps1")).unwrap();
    assert!(ev_txt.contains("[switch]$Restore"), "02-search-everything.ps1 must expose -Restore");
    assert!(ev_txt.contains("Remove-ItemProperty -Path $runKey -Name 'Everything_BetterAIWin'"));
    assert!(ev_txt.contains("Find-ExistingEverything") && ev_txt.contains("Update-EverythingIni"));
    let admin_start = ev_txt.find("if ($isAdmin)").expect("admin block");
    let tail = &ev_txt[admin_start..];
    let upd = tail.find("Update-EverythingIni -IniPath $evIni").expect("INI upsert before service start");
    let start = tail.find("Start-Service -Name 'Everything'").expect("service start");
    assert!(upd < start, "02-search-everything.ps1 must update Everything.ini BEFORE starting the NTFS service");
    let mac_txt = fs::read_to_string(root.join("scripts/modules/04-mac-feel.ps1")).unwrap();
    assert!(mac_txt.contains("[switch]$Restore") && mac_txt.contains("Remove-ItemProperty -Path $runKey -Name 'QuickLook_BetterAIWin'"));
    let os_txt = fs::read_to_string(root.join("scripts/modules/03-os-unlock.ps1")).unwrap();
    assert!(os_txt.contains("Update-EverythingIni") && os_txt.contains("admin-snapshot.json"));
}

#[test]
fn bootstrap_preserves_failed_module_exit_code() {
    let t = tmp_dir("bootstrap");
    let scripts = t.join("scripts").join("modules");
    fs::create_dir_all(&scripts).unwrap();
    fs::copy(repo_root().join("bootstrap.ps1"), t.join("bootstrap.ps1")).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_baw"), t.join("baw.exe")).unwrap();
    fs::write(scripts.join("01-cli-scoop.ps1"), "exit 17\n").unwrap();
    let out = Command::new("powershell.exe")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(t.join("bootstrap.ps1"))
        .args(["-Modules", "cli,zones", "-DryRun"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(17));
    assert!(!String::from_utf8_lossy(&out.stdout).contains("Running module: zones"));
    let _ = fs::remove_dir_all(&t);
}

#[test]
fn profile_rollback_dry_run_leaves_files_unchanged() {
    let t = tmp_dir("profile-preview");
    let backup = t.join("backups").join("os-unlock").join("fixture");
    fs::create_dir_all(&backup).unwrap();
    let target = t.join("profile.ps1");
    fs::write(&target, "keep this file").unwrap();
    fs::write(
        backup.join("manifest.json"),
        serde_json::json!({"entries": [{"target": target, "existed": false}]}).to_string(),
    )
    .unwrap();
    let out = Command::new("powershell.exe")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(repo_root().join("scripts/modules/03-os-unlock.ps1"))
        .args(["-Rollback", "-DryRun", "-StateDir"])
        .arg(&t)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(fs::read_to_string(target).unwrap(), "keep this file");
    let _ = fs::remove_dir_all(&t);
}

#[test]
fn doctors_run_is_read_only_and_cli_report_pipeline_works() {
    let out = baw().args(["doctor", "--json"]).output().unwrap();
    assert!(out.status.success());
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    for key in ["timestamp", "os", "drives", "os_flags", "cli", "apps", "everything_ipc", "agents", "zones"] {
        assert!(v.get(key).is_some(), "doctor json missing key {key}");
    }
    assert!(v["cli"].get("rg").is_some());

    let t = tmp_dir("doctor");
    let state = t.join("state");
    let report = t.join("report.md");
    let out = baw()
        .args(["doctor", "--state-dir"])
        .arg(&state)
        .args(["--save-before", "--save-after", "--report"])
        .arg(&report)
        .output()
        .unwrap();
    assert!(out.status.success(), "doctor pipeline failed: {}", String::from_utf8_lossy(&out.stderr));
    assert!(state.join("snapshots").join("before.json").is_file());
    assert!(state.join("snapshots").join("after.json").is_file());
    let md = fs::read_to_string(&report).unwrap();
    assert!(md.contains("Before vs. After") && md.contains("Generated by") && md.contains("Golden CLI Ready"));
    let _ = fs::remove_dir_all(&t);
}

#[test]
fn doctor_reports_snapshot_and_report_write_failures() {
    let t = tmp_dir("doctor-write-errors");
    let blocker = t.join("file-blocker");
    fs::write(&blocker, "file blocks directory creation").unwrap();

    let snapshot = baw()
        .args(["doctor", "--state-dir"])
        .arg(&blocker)
        .arg("--save-before")
        .output()
        .unwrap();
    assert!(!snapshot.status.success(), "snapshot write failure must be reported as an error");
    assert!(
        String::from_utf8_lossy(&snapshot.stderr).contains("could not write"),
        "missing snapshot error: {}",
        String::from_utf8_lossy(&snapshot.stderr)
    );

    let report_path = blocker.join("report.md");
    let report = baw().args(["doctor", "--report"]).arg(report_path).output().unwrap();
    assert!(!report.status.success(), "report write failure must be reported as an error");
    assert!(
        String::from_utf8_lossy(&report.stderr).contains("could not write"),
        "missing report error: {}",
        String::from_utf8_lossy(&report.stderr)
    );
    let _ = fs::remove_dir_all(&t);
}

#[test]
fn zone_cli_init_shim_audit_find_work_end_to_end() {
    let t = tmp_dir("zone");
    let state = t.join("state");
    let hot = t.join("D");
    let cold = t.join("E");
    let shim_dir = t.join("bin");
    let out = baw()
        .args(["zone", "--state-dir"])
        .arg(&state)
        .arg("init")
        .arg("--hot-root")
        .arg(&hot)
        .arg("--cold-root")
        .arg(&cold)
        .args(["--mode", "scaffold", "--install-shim"])
        .arg(&shim_dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "zone init failed: {}", String::from_utf8_lossy(&out.stderr));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["zone_count"], serde_json::json!(7));
    assert!(PathBuf::from(v["manifest_path"].as_str().unwrap()).is_file());
    assert!(hot.join("20_PROJECTS").is_dir() && cold.join("90_ARCHIVE").is_dir());
    let shim = shim_dir.join("zone.cmd");
    assert!(shim.is_file(), "shim zone.cmd not created");
    let shim_txt = fs::read_to_string(&shim).unwrap();
    assert!(shim_txt.contains("zone --manifest"), "shim must call `baw zone --manifest`: {shim_txt}");
    let audit = baw().args(["zone", "--state-dir"]).arg(&state).arg("audit").output().unwrap();
    assert!(audit.status.success(), "audit should pass: {}", String::from_utf8_lossy(&audit.stdout));
    let find = baw().args(["zone", "--state-dir"]).arg(&state).args(["find", "archive"]).output().unwrap();
    let ftxt = String::from_utf8_lossy(&find.stdout);
    assert!(ftxt.contains("[90_ARCHIVE]"), "find output unexpected: {ftxt}");
    let _ = fs::remove_dir_all(&t);
}
