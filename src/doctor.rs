//! Read-only environment doctor & before/after comparison report generator.
use crate::util::*;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const GOLDEN_CLIS: [&str; 13] = ["scoop", "es", "rg", "fd", "jq", "fzf", "bat", "7z", "uv", "gh", "pwsh", "git", "zone"];

#[cfg(windows)]
mod k32 {
    #[link(name = "kernel32")]
    extern "system" {
        pub fn GetLogicalDrives() -> u32;
        pub fn GetDriveTypeW(lp_root: *const u16) -> u32;
        pub fn GetDiskFreeSpaceExW(dir: *const u16, free_avail: *mut u64, total: *mut u64, total_free: *mut u64) -> i32;
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn disk_usage(root: &str) -> Option<(u64, u64)> {
    #[cfg(windows)]
    unsafe {
        let w = wide(root);
        let mut free = 0u64;
        let mut total = 0u64;
        let mut total_free = 0u64;
        if k32::GetDiskFreeSpaceExW(w.as_ptr(), &mut free, &mut total, &mut total_free) != 0 && total > 0 {
            return Some((total, free));
        }
    }
    let _ = root;
    None
}

fn round1(bytes: u64) -> f64 {
    let gb = bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    (gb * 10.0).round() / 10.0
}

/// Fixed logical drives with letter / total_gb / free_gb.
pub fn detect_drives() -> Vec<Value> {
    let mut drives = Vec::new();
    #[cfg(windows)]
    unsafe {
        let mask = k32::GetLogicalDrives();
        for idx in 0..26u32 {
            if mask & (1 << idx) == 0 {
                continue;
            }
            let letter = (b'A' + idx as u8) as char;
            let root = format!("{letter}:\\");
            let w = wide(&root);
            if k32::GetDriveTypeW(w.as_ptr()) != 3 {
                continue; // DRIVE_FIXED only
            }
            if let Some((total, free)) = disk_usage(&root) {
                drives.push(json!({"letter": letter.to_string(), "total_gb": round1(total), "free_gb": round1(free)}));
            }
        }
    }
    if drives.is_empty() {
        let home = home_dir();
        let root = home.to_string_lossy().to_string();
        if let Some((total, free)) = disk_usage(&root) {
            drives.push(json!({"letter": "C", "total_gb": round1(total), "free_gb": round1(free)}));
        } else {
            drives.push(json!({"letter": "C", "total_gb": 0.0, "free_gb": 0.0}));
        }
    }
    drives
}

pub fn detect_installed_apps(cfg: &Value) -> Value {
    let mut everything = false;
    let mut quicklook = false;
    let mut powertoys = false;
    let bases = [
        r"HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall",
        r"HKLM\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall",
    ];
    for base in bases {
        for name in reg_find_values(base, "DisplayName") {
            let low = name.to_lowercase();
            if low.contains("everything") {
                everything = true;
            }
            if low.contains("quicklook") {
                quicklook = true;
            }
            if low.contains("powertoys") {
                powertoys = true;
            }
        }
    }
    let scoop_root = std::env::var_os("SCOOP")
        .map(PathBuf::from)
        .or_else(|| cfg.get("scoop_dir").and_then(|v| v.as_str()).map(PathBuf::from))
        .unwrap_or_else(|| home_dir().join("scoop"));
    if scoop_root.join("apps").join("everything").join("current").exists() {
        everything = true;
    }
    if scoop_root.join("apps").join("quicklook").join("current").exists() {
        quicklook = true;
    }
    if which("es").is_some() || which("Everything").is_some() {
        everything = true;
    }
    json!({"everything": everything, "quicklook": quicklook, "powertoys": powertoys})
}

/// Actively probe `es -get-result-count` so Everything IPC is verified, not assumed.
pub fn probe_everything_ipc(timeout_ms: u64) -> Value {
    let Some(es) = which("es") else {
        return json!({"installed": false, "ipc_ready": false, "indexed_count": Value::Null, "status": "missing", "hint": ""});
    };
    let spawned = Command::new(&es)
        .args(["-get-result-count"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = spawned else {
        return json!({"installed": true, "ipc_ready": false, "indexed_count": Value::Null, "status": "ipc_not_ready",
            "hint": "es IPC probe timed out or failed; ensure Everything tray client is running."});
    };
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_status)) => break,
            Ok(None) => {
                if start.elapsed() > Duration::from_millis(timeout_ms) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return json!({"installed": true, "ipc_ready": false, "indexed_count": Value::Null, "status": "ipc_not_ready",
                        "hint": "es IPC probe timed out or failed; ensure Everything tray client is running."});
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            Err(_) => break,
        }
    }
    let out = child.wait_with_output().ok();
    let (status_ok, text) = match out {
        Some(o) => (o.status.success(), String::from_utf8_lossy(&o.stdout).trim().to_string()),
        None => (false, String::new()),
    };
    if status_ok {
        if let Ok(n) = text.parse::<u64>() {
            return json!({"installed": true, "ipc_ready": true, "indexed_count": n, "status": "ready", "hint": ""});
        }
    }
    json!({"installed": true, "ipc_ready": false, "indexed_count": Value::Null, "status": "ipc_not_ready",
        "hint": "Everything IPC not ready (start Everything tray client or configure -instance for Everything 1.5)."})
}

fn detect_agents(home: &Path) -> Value {
    let has = |p: &str| home.join(p).exists();
    json!({"claude": has(".claude"), "gemini": has(".gemini"), "codex": has(".codex"), "cursor": has(".cursor"), "dsh": has(".dsh")})
}

fn is_store_python_stub(path: &str) -> bool {
    path.replace('/', "\\").to_lowercase().contains("\\microsoft\\windowsapps\\python")
}

fn real_python() -> String {
    for name in ["python", "python3", "py"] {
        if let Some(p) = which(name) {
            let s = p.to_string_lossy().to_string();
            if !is_store_python_stub(&s) {
                return s;
            }
        }
    }
    String::new()
}

pub fn collect_snapshot(state_dir: &Path) -> Value {
    let home = home_dir();
    let mut cfg = Value::Object(Default::default());
    if let Some(text) = read_text_lossy(&state_dir.join("config.json")) {
        if let Ok(v) = serde_json::from_str::<Value>(&text) {
            cfg = v;
        }
    }
    let dev_mode = parse_reg_dword(reg_value(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock", "AllowDevelopmentWithoutDevLicense"));
    let long_paths = parse_reg_dword(reg_value(r"HKLM\SYSTEM\CurrentControlSet\Control\FileSystem", "LongPathsEnabled"));
    let acp = reg_value(r"HKLM\SYSTEM\CurrentControlSet\Control\Nls\CodePage", "ACP").unwrap_or_else(|| "unknown".into());
    let py_exe = real_python();

    let mut cli = serde_json::Map::new();
    for name in GOLDEN_CLIS {
        cli.insert(name.to_string(), Value::Bool(which(name).is_some()));
    }
    let root_map = cfg.get("root_map").and_then(|v| v.as_str()).unwrap_or("").to_string();

    let cur = r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let release = reg_value(cur, "DisplayVersion").unwrap_or_default();
    let version = reg_value(cur, "CurrentBuild").unwrap_or_default();

    json!({
        "timestamp": chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
        "os": {"system": "Windows", "release": release, "version": version},
        "drives": detect_drives(),
        "os_flags": {
            "dev_mode": dev_mode == 1,
            "long_paths": long_paths == 1,
            "acp": acp,
            "python_utf8": std::env::var("PYTHONUTF8").map(|v| v == "1").unwrap_or(false),
            "real_python": !py_exe.is_empty(),
        },
        "cli": Value::Object(cli),
        "apps": detect_installed_apps(&cfg),
        "everything_ipc": probe_everything_ipc(2000),
        "agents": detect_agents(&home),
        "zones": {"configured": !root_map.is_empty() && Path::new(&root_map).exists(), "root_map": root_map},
    })
}

fn yn(v: bool) -> &'static str {
    if v { "ON" } else { "OFF" }
}

fn fmt_thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn fmt_everything_status(snap: &Value) -> String {
    let installed = snap.pointer("/apps/everything").and_then(|v| v.as_bool()).unwrap_or(false);
    let Some(ipc) = snap.get("everything_ipc").filter(|v| v.is_object()) else {
        return yn(installed).to_string();
    };
    let ready = ipc.get("ipc_ready").and_then(|v| v.as_bool()).unwrap_or(false);
    if ready {
        return match ipc.get("indexed_count").and_then(|v| v.as_u64()) {
            Some(n) => format!("ON (IPC ready, {} items)", fmt_thousands(n)),
            None => "ON (IPC ready)".to_string(),
        };
    }
    let ipc_installed = ipc.get("installed").and_then(|v| v.as_bool()).unwrap_or(false);
    if installed || ipc_installed {
        return "INSTALLED (IPC not ready)".to_string();
    }
    "OFF".to_string()
}

pub fn render_comparison_markdown(before: &Value, after: &Value) -> String {
    let b_flags = before.get("os_flags").cloned().unwrap_or(Value::Null);
    let a_flags = after.get("os_flags").cloned().unwrap_or(Value::Null);
    let b_cli = before.get("cli").cloned().unwrap_or(Value::Null);
    let a_cli = after.get("cli").cloned().unwrap_or(Value::Null);
    let b_apps = before.get("apps").cloned().unwrap_or(Value::Null);
    let a_apps = after.get("apps").cloned().unwrap_or(Value::Null);
    let bf = |k: &str| b_flags.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
    let af = |k: &str| a_flags.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
    let cli_names = |v: &Value| -> Vec<String> {
        v.as_object().map(|m| m.iter().filter(|(_, x)| x.as_bool().unwrap_or(false)).map(|(k, _)| k.clone()).collect()).unwrap_or_default()
    };
    let b_cli_ok = cli_names(&b_cli);
    let a_cli_ok = cli_names(&a_cli);
    let total = a_cli.as_object().map(|m| m.len()).unwrap_or(0);
    let newly: Vec<String> = a_cli_ok.iter().filter(|k| !b_cli.get(k.as_str()).and_then(|v| v.as_bool()).unwrap_or(false)).cloned().collect();
    let agents: Vec<String> = after.get("agents").and_then(|v| v.as_object()).map(|m| m.iter().filter(|(_, x)| x.as_bool().unwrap_or(false)).map(|(k, _)| format!("`{k}`")).collect()).unwrap_or_default();
    let agents_line = if agents.is_empty() { "(none detected)".to_string() } else { agents.join(", ") };
    let ts = |v: &Value| v.get("timestamp").and_then(|x| x.as_str()).unwrap_or("N/A").to_string();
    let os_sys = after.pointer("/os/system").and_then(|x| x.as_str()).unwrap_or("Windows");
    let os_rel = after.pointer("/os/release").and_then(|x| x.as_str()).unwrap_or("");
    let lines = vec![
        "# Better AI Windows — Upgrade Comparison Report".to_string(),
        String::new(),
        format!("- **Before Snapshot**: `{}`", ts(before)),
        format!("- **After Snapshot**: `{}`", ts(after)),
        format!("- **OS**: `{} {}`", os_sys, os_rel),
        String::new(),
        "## Before vs. After".to_string(),
        String::new(),
        "| Dimension | Before | After |".to_string(),
        "|---|---|---|".to_string(),
        format!("| Developer Mode (开发者模式) | {} | {} |", yn(bf("dev_mode")), yn(af("dev_mode"))),
        format!("| Win32 Long Paths (长路径) | {} | {} |", yn(bf("long_paths")), yn(af("long_paths"))),
        format!("| Python UTF-8 (`PYTHONUTF8=1`) | {} | {} |", yn(bf("python_utf8")), yn(af("python_utf8"))),
        format!("| Golden CLI Ready | {}/{} | {}/{} (Added: {}) |", b_cli_ok.len(), total, a_cli_ok.len(), total, if newly.is_empty() { "None".to_string() } else { newly.join(", ") }),
        format!("| Everything + `es` Search | {} | {} |", fmt_everything_status(before), fmt_everything_status(after)),
        format!("| QuickLook Space Preview | {} | {} |", yn(b_apps.get("quicklook").and_then(|v| v.as_bool()).unwrap_or(false)), yn(a_apps.get("quicklook").and_then(|v| v.as_bool()).unwrap_or(false))),
        format!("| Microsoft PowerToys | {} | {} |", yn(b_apps.get("powertoys").and_then(|v| v.as_bool()).unwrap_or(false)), yn(a_apps.get("powertoys").and_then(|v| v.as_bool()).unwrap_or(false))),
        format!("| Block-Zone Asset Map (`zone`) | {} | {} |", yn(before.pointer("/zones/configured").and_then(|v| v.as_bool()).unwrap_or(false)), yn(after.pointer("/zones/configured").and_then(|v| v.as_bool()).unwrap_or(false))),
        String::new(),
        "## Detected Coding Agents".to_string(),
        String::new(),
        agents_line,
        String::new(),
        "---".to_string(),
        "*Generated by [Better AI Windows](https://github.com/pzpyyy/better-windows-for-ai) — Created by Hanqing & Gemini.*".to_string(),
        String::new(),
    ];
    lines.join("\n")
}

fn arg_val(args: &[String], i: &mut usize) -> Option<String> {
    if *i + 1 < args.len() {
        *i += 1;
        Some(args[*i].clone())
    } else {
        None
    }
}

fn write_output(path: &Path, content: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, content)
}

/// `baw doctor [--json] [--save-before] [--save-after] [--report PATH] [--state-dir DIR]`
pub fn run(args: &[String]) -> i32 {
    let mut as_json = false;
    let mut save_before = false;
    let mut save_after = false;
    let mut report = String::new();
    let mut state_dir: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--json" => as_json = true,
            "--save-before" => save_before = true,
            "--save-after" => save_after = true,
            "--report" => report = arg_val(args, &mut i).unwrap_or_default(),
            "--state-dir" => state_dir = arg_val(args, &mut i).map(PathBuf::from),
            other => {
                eprintln!("[warn] doctor: unknown argument {other}");
            }
        }
        i += 1;
    }
    let state = state_dir.map(|p| std::env::current_dir().unwrap_or_default().join(p)).unwrap_or_else(default_state_dir);
    let snap = collect_snapshot(&state);
    let snap_dir = state.join("snapshots");

    if save_before || save_after {
        let snapshot_text = match serde_json::to_string_pretty(&snap) {
            Ok(text) => text,
            Err(error) => {
                eprintln!("[ERR] doctor: could not serialize snapshot: {error}");
                return 1;
            }
        };
        for (enabled, name) in [(save_before, "before.json"), (save_after, "after.json")] {
            if enabled {
                let path = snap_dir.join(name);
                if let Err(error) = write_output(&path, &snapshot_text) {
                    eprintln!("[ERR] doctor: could not write {}: {error}", path.display());
                    return 1;
                }
            }
        }
    }
    if !report.is_empty() {
        let before = read_text_lossy(&snap_dir.join("before.json"))
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .unwrap_or_else(|| snap.clone());
        let md = render_comparison_markdown(&before, &snap);
        let out = PathBuf::from(&report);
        if let Err(error) = write_output(&out, &md) {
            eprintln!("[ERR] doctor: could not write {}: {error}", out.display());
            return 1;
        }
    }

    if as_json {
        println!("{}", serde_json::to_string_pretty(&snap).unwrap_or_default());
    } else {
        let flags = snap.get("os_flags").cloned().unwrap_or(Value::Null);
        let flag = |k: &str| flags.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
        let cli = snap.get("cli").and_then(|v| v.as_object()).cloned().unwrap_or_default();
        let cli_ok = cli.values().filter(|v| v.as_bool().unwrap_or(false)).count();
        println!("=== Better AI Windows Doctor (v{}) ===", env!("CARGO_PKG_VERSION"));
        let drive_parts: Vec<String> = snap.get("drives").and_then(|v| v.as_array()).map(|arr| arr.iter().map(|d| format!("{}: ({}G free)", d.get("letter").and_then(|x| x.as_str()).unwrap_or("?"), d.get("free_gb").and_then(|x| x.as_f64()).unwrap_or(0.0))).collect()).unwrap_or_default();
        println!("Drives     : {}", drive_parts.join(", "));
        println!("OS Flags   : DevMode={} | LongPaths={} | PYTHONUTF8={}", yn(flag("dev_mode")), yn(flag("long_paths")), yn(flag("python_utf8")));
        println!("Golden CLI : {}/{} ready", cli_ok, cli.len());
        let apps = snap.get("apps").cloned().unwrap_or(Value::Null);
        let app_parts: Vec<String> = apps.as_object().map(|m| m.iter().map(|(k, v)| format!("{}={}", k, yn(v.as_bool().unwrap_or(false)))).collect()).unwrap_or_default();
        println!("Apps       : {}", app_parts.join(" | "));
        let ipc = snap.get("everything_ipc").cloned().unwrap_or(Value::Null);
        match ipc.get("status").and_then(|v| v.as_str()).unwrap_or("") {
            "ipc_not_ready" => println!("Everything : IPC NOT READY — {}", ipc.get("hint").and_then(|v| v.as_str()).unwrap_or("")),
            "ready" => println!("Everything : IPC ready ({} indexed items)", fmt_thousands(ipc.get("indexed_count").and_then(|v| v.as_u64()).unwrap_or(0))),
            _ => {}
        }
        let agents: Vec<String> = snap.get("agents").and_then(|v| v.as_object()).map(|m| m.iter().filter(|(_, x)| x.as_bool().unwrap_or(false)).map(|(k, _)| k.clone()).collect()).unwrap_or_default();
        println!("Agents     : {}", if agents.is_empty() { "none".to_string() } else { agents.join(", ") });
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn store_stub_detection() {
        assert!(is_store_python_stub(r"C:\Users\<user>\AppData\Local\Microsoft\WindowsApps\python.exe"));
        assert!(!is_store_python_stub(r"C:\Python311\python.exe"));
    }

    #[test]
    fn thousands_formatting() {
        assert_eq!(fmt_thousands(0), "0");
        assert_eq!(fmt_thousands(999), "999");
        assert_eq!(fmt_thousands(1000), "1,000");
        assert_eq!(fmt_thousands(2744250), "2,744,250");
    }

    #[test]
    fn installed_apps_use_the_persisted_scoop_directory() {
        let root = std::env::temp_dir().join(format!("baw-doctor-scoop-{}", std::process::id()));
        let quicklook = root.join("apps").join("quicklook").join("current");
        fs::create_dir_all(&quicklook).unwrap();
        let apps = detect_installed_apps(&json!({"scoop_dir": root.clone()}));
        assert_eq!(apps["quicklook"], true);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn comparison_markdown_shows_deltas() {
        let before = json!({
            "timestamp": "2026-12-19T10:00:00", "os": {"system": "Windows", "release": "25H2"},
            "os_flags": {"dev_mode": false, "long_paths": false, "python_utf8": false},
            "cli": {"frp": false, "git": true, "rg": false},
            "apps": {"everything": false, "quicklook": false, "powertoys": false},
            "everything_ipc": {"installed": false, "ipc_ready": false, "status": "missing"},
            "agents": {"dsh": true}, "zones": {"configured": false}
        });
        let after = json!({
            "timestamp": "2026-12-19T11:00:00", "os": {"system": "Windows", "release": "25H2"},
            "os_flags": {"dev_mode": true, "long_paths": true, "python_utf8": true},
            "cli": {"frp": true, "git": true, "rg": true},
            "apps": {"everything": true, "quicklook": true, "powertoys": true},
            "everything_ipc": {"installed": true, "ipc_ready": true, "indexed_count": 2744250, "status": "ready"},
            "agents": {"claude": true, "dsh": true}, "zones": {"configured": true}
        });
        let md = render_comparison_markdown(&before, &after);
        assert!(md.contains("| Developer Mode (开发者模式) | OFF | ON |"));
        assert!(md.contains("ON (IPC ready, 2,744,250 items)"));
        assert!(md.contains("Added: frp, rg"));
        assert!(md.contains("Golden CLI Ready | 1/3 | 3/3"));
        assert!(md.contains("`claude`, `dsh`"));
    }
}
