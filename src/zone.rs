//! Universal Block-Zone Asset Tree CLI (`baw zone ...`) — Disk = Truth asset map.
use crate::util::*;
use serde_json::{json, Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

pub const STANDARD_ZONES: [(&str, &str, &str); 7] = [
    ("00_INBOX", "hot", "Downloads, drops, and temporary staging"),
    ("10_AI_ZONES", "hot", "AI master asset map (ROOT_MAP.md, asset-tree.json) and agent hubs"),
    ("20_PROJECTS", "hot", "Active coding projects and repositories"),
    ("30_MEDIA", "hot", "Photography, video editing, and visual assets"),
    ("50_APPS", "hot", "Portable tools and Scoop user-space apps"),
    ("60_GAMES", "hot", "Active game libraries and launchers"),
    ("90_ARCHIVE", "cold", "Canonical backups (Bak) and reusable retired quarantine"),
];

pub const SYSTEM_IGNORE: [&str; 11] = [
    "$recycle.bin",
    "system volume information",
    "windows",
    "program files",
    "program files (x86)",
    "programdata",
    "recovery",
    "perflogs",
    "msocache",
    "config.msi",
    "users",
];

#[cfg(windows)]
mod k32 {
    #[link(name = "kernel32")]
    extern "system" {
        pub fn GetLogicalDrives() -> u32;
        pub fn GetDriveTypeW(lp_root: *const u16) -> u32;
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn detect_fixed_drives() -> Vec<String> {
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
            if k32::GetDriveTypeW(w.as_ptr()) == 3 {
                drives.push(letter.to_string());
            }
        }
    }
    if drives.is_empty() {
        drives.push("C".into());
    }
    drives
}

pub fn resolve_default_roots(drives: &[String], home: &Path) -> (PathBuf, PathBuf) {
    let clean: Vec<String> = drives.iter().map(|d| d.trim().trim_end_matches([':', '\\']).to_uppercase()).filter(|d| !d.is_empty()).collect();
    let non_c: Vec<&String> = clean.iter().filter(|d| d.as_str() != "C").collect();
    if non_c.is_empty() {
        let ws = home.join("AIWorkspace");
        return (ws.clone(), ws);
    }
    let hot = PathBuf::from(format!("{}:\\", non_c[0]));
    let cold = if non_c.len() >= 2 { PathBuf::from(format!("{}:\\", non_c[1])) } else { hot.clone() };
    (hot, cold)
}

pub fn is_reparse_point(path: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else { return false };
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x0400 != 0 // FILE_ATTRIBUTE_REPARSE_POINT (junctions included)
    }
    #[cfg(not(windows))]
    false
}

/// Strip the `\\?\` verbatim prefix that `fs::canonicalize` adds on Windows.
fn clean_path(p: &Path) -> String {
    let s = p.to_string_lossy().to_string();
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        if rest.len() >= 3 && rest.as_bytes()[1] == b':' {
            return rest.to_string();
        }
        if let Some(r2) = rest.strip_prefix("UNC\\") {
            return format!(r"\\{r2}");
        }
    }
    s
}

fn abs(p: &Path) -> PathBuf {
    std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf())
}

fn write_json(path: &Path, value: &Value) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value).map_err(|e| format!("Could not serialize {}: {e}", path.display()))?;
    fs::write(path, format!("{text}\n")).map_err(|e| format!("Could not write {}: {e}", path.display()))
}

fn save_state_config(state: &Path, updates: &[(&str, String)]) -> Result<(), String> {
    fs::create_dir_all(state).map_err(|e| format!("Could not create {}: {e}", state.display()))?;
    let cfg_path = state.join("config.json");
    let mut cfg: Map<String, Value> = if cfg_path.exists() {
        let text = read_text_lossy(&cfg_path).ok_or_else(|| format!("Could not read {}", cfg_path.display()))?;
        let value: Value = serde_json::from_str(&text).map_err(|e| format!("Invalid {}: {e}", cfg_path.display()))?;
        value.as_object().cloned().ok_or_else(|| format!("Expected a JSON object in {}", cfg_path.display()))?
    } else {
        Map::new()
    };
    for (k, v) in updates {
        cfg.insert(k.to_string(), Value::String(v.clone()));
    }
    write_json(&cfg_path, &Value::Object(cfg))
}

fn render_zone_card(zone: &Value) -> String {
    let s = |k: &str| zone.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let mut lines = vec![
        format!("# {} — {}", s("id"), s("purpose")),
        String::new(),
        format!("- **Tier**: `{}`", s("tier")),
        format!("- **Canonical Root**: `{}`", s("zone_root")),
        String::new(),
        "## Registered Entries".to_string(),
        String::new(),
    ];
    let entries = zone.get("entries").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    if entries.is_empty() {
        lines.push("*(Empty zone — ready for assets)*".into());
    } else {
        for e in &entries {
            let name = e.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let cpath = e.get("canonical_path").and_then(|v| v.as_str()).unwrap_or("");
            let ident = e.get("real_identity").and_then(|v| v.as_str()).unwrap_or("");
            lines.push(format!("- **{name}** (`{cpath}`) — {ident}"));
        }
    }
    lines.push(String::new());
    lines.join("\n")
}

fn render_root_map(data: &Value) -> String {
    let updated = data.get("updated").and_then(|v| v.as_str()).unwrap_or("");
    let mut lines = vec![
        "# Whole-PC Block-Zone Asset Map (ROOT_MAP)".to_string(),
        String::new(),
        format!("- **Updated**: `{updated}`"),
        "- **Principle**: **Disk = Truth** — every asset points to its single physical canonical path.".to_string(),
        String::new(),
        "## Zones".to_string(),
        String::new(),
        "| Zone | Tier | Canonical Root | Purpose |".to_string(),
        "|---|---|---|---|".to_string(),
    ];
    if let Some(zs) = data.get("zones").and_then(|v| v.as_array()) {
        for z in zs {
            let g = |k: &str| z.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
            lines.push(format!("| `{}` | `{}` | `{}` | {} |", g("id"), g("tier"), g("zone_root"), g("purpose")));
        }
    }
    lines.push(String::new());
    lines.join("\n")
}

pub fn generate_cards(manifest_path: &Path) -> Result<Vec<PathBuf>, String> {
    let text = read_text_lossy(manifest_path).ok_or_else(|| format!("Could not read {}", manifest_path.display()))?;
    let data = serde_json::from_str::<Value>(&text).map_err(|e| format!("Invalid {}: {e}", manifest_path.display()))?;
    let mut written = Vec::new();
    let dir = manifest_path.parent().unwrap_or(Path::new("."));
    let root_map = dir.join("ROOT_MAP.md");
    fs::write(&root_map, render_root_map(&data)).map_err(|e| format!("Could not write {}: {e}", root_map.display()))?;
    written.push(root_map);
    if let Some(zs) = data.get("zones").and_then(|v| v.as_array()) {
        for z in zs {
            if let Some(zroot) = z.get("zone_root").and_then(|v| v.as_str()) {
                let zr = Path::new(zroot);
                if zr.is_dir() {
                    let card = zr.join("_ZONE.md");
                    fs::write(&card, render_zone_card(z)).map_err(|e| format!("Could not write {}: {e}", card.display()))?;
                    written.push(card);
                }
            }
        }
    }
    Ok(written)
}

fn entry(name: &str, ident: &str, cpath: &Path, tags: &[&str]) -> Value {
    json!({"name": name, "real_identity": ident, "canonical_path": cpath.to_string_lossy(), "tags": tags})
}

pub fn init_zones(hot_root: &Path, cold_root: &Path, mode: &str, dry_run: bool, state_dir: Option<&Path>) -> Result<Value, String> {
    if mode != "register-only" && mode != "scaffold" {
        return Err(format!("Invalid zone mode: {mode}"));
    }
    let hot_root = abs(hot_root);
    let cold_root = abs(cold_root);
    let ai_zone_dir = hot_root.join("10_AI_ZONES");
    let manifest_path = ai_zone_dir.join("asset-tree.json");

    let mut managed: Vec<String> = vec![hot_root.to_string_lossy().to_string(), cold_root.to_string_lossy().to_string()];
    managed.sort();
    managed.dedup();

    let mut zones: Vec<Value> = Vec::new();
    if mode == "scaffold" {
        for (zid, tier, purpose) in STANDARD_ZONES {
            let base = if tier == "hot" { &hot_root } else { &cold_root };
            let zpath = base.join(zid);
            let mut entries: Vec<Value> = Vec::new();
            if zid == "10_AI_ZONES" {
                entries.push(entry("ROOT_MAP.md", "Master asset map for humans and AI agents", &zpath.join("ROOT_MAP.md"), &["map", "index", "root"]));
                entries.push(entry("asset-tree.json", "Machine-readable asset manifest (SSOT)", &zpath.join("asset-tree.json"), &["json", "manifest", "ssot"]));
            } else if zid == "90_ARCHIVE" {
                entries.push(entry("Bak", "Canonical backup warehouse", &zpath.join("Bak"), &["bak", "backup", "archive"]));
                entries.push(entry("quarantine", "Reusable retired projects quarantine", &zpath.join("quarantine"), &["quarantine", "retired", "archive"]));
            }
            zones.push(json!({"id": zid, "tier": tier, "zone_root": zpath.to_string_lossy(), "purpose": purpose, "entries": entries}));
        }
        if !dry_run {
            for z in &zones {
                if let Some(zr) = z.get("zone_root").and_then(|v| v.as_str()) {
                    fs::create_dir_all(zr).map_err(|e| format!("Could not create zone root {zr}: {e}"))?;
                }
            }
            let bak = cold_root.join("90_ARCHIVE").join("Bak");
            fs::create_dir_all(&bak).map_err(|e| format!("Could not create {}: {e}", bak.display()))?;
            let quarantine = cold_root.join("90_ARCHIVE").join("quarantine");
            fs::create_dir_all(&quarantine).map_err(|e| format!("Could not create {}: {e}", quarantine.display()))?;
        }
    } else {
        let mut existing: Vec<Value> = Vec::new();
        let mut seen: Vec<String> = Vec::new();
        for root_str in &managed {
            let rdir = Path::new(root_str);
            if !rdir.is_dir() {
                continue;
            }
            let read_dir = fs::read_dir(rdir).map_err(|e| format!("Could not read {}: {e}", rdir.display()))?;
            let mut children = Vec::new();
            for child in read_dir {
                children.push(child.map_err(|e| format!("Could not read an entry in {}: {e}", rdir.display()))?.path());
            }
            children.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default());
            for child in children {
                let name = child.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                let low = name.to_lowercase();
                if SYSTEM_IGNORE.contains(&low.as_str()) || name == "10_AI_ZONES" || name.starts_with('.') {
                    continue;
                }
                if child.is_dir() {
                    let key = child.to_string_lossy().to_lowercase();
                    if seen.contains(&key) {
                        continue;
                    }
                    seen.push(key);
                    existing.push(json!({
                        "name": name,
                        "real_identity": format!("Registered existing directory ({name})"),
                        "canonical_path": child.to_string_lossy(),
                        "tags": [low],
                    }));
                }
            }
        }
        zones.push(json!({
            "id": "10_AI_ZONES", "tier": "hot", "zone_root": ai_zone_dir.to_string_lossy(),
            "purpose": "AI master asset map and registered directories (zero-move register-only mode)",
            "entries": existing,
        }));
    }

    let manifest = json!({
        "schema_version": "1.0",
        "updated": chrono::Local::now().format("%Y-%m-%d").to_string(),
        "mode": mode,
        "managed_roots": managed,
        "compat_aliases": [],
        "zones": zones,
    });

    if !dry_run {
        fs::create_dir_all(&ai_zone_dir).map_err(|e| format!("Could not create {}: {e}", ai_zone_dir.display()))?;
        if manifest_path.is_file() {
            let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S%.6f").to_string();
            let backup = ai_zone_dir.join(format!("asset-tree.json.{stamp}.bak"));
            fs::copy(&manifest_path, &backup).map_err(|e| format!("Could not back up {} to {}: {e}", manifest_path.display(), backup.display()))?;
        }
        write_json(&manifest_path, &manifest)?;
        generate_cards(&manifest_path)?;
        if let Some(st) = state_dir {
            save_state_config(
                st,
                &[
                    ("root_map", ai_zone_dir.join("ROOT_MAP.md").to_string_lossy().to_string()),
                    ("manifest_path", manifest_path.to_string_lossy().to_string()),
                    ("hot_root", hot_root.to_string_lossy().to_string()),
                    ("cold_root", cold_root.to_string_lossy().to_string()),
                ],
            )?;
        }
    }

    Ok(json!({
        "dry_run": dry_run,
        "mode": mode,
        "manifest_path": manifest_path.to_string_lossy(),
        "root_map": ai_zone_dir.join("ROOT_MAP.md").to_string_lossy(),
        "zone_count": manifest.get("zones").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0),
    }))
}

pub fn find_entries(manifest: &Value, query: &str) -> Vec<Value> {
    let q = query.trim().to_lowercase();
    let mut hits = Vec::new();
    let Some(zs) = manifest.get("zones").and_then(|v| v.as_array()) else { return hits };
    for z in zs {
        let zid = z.get("id").and_then(|v| v.as_str()).unwrap_or("");
        let purpose = z.get("purpose").and_then(|v| v.as_str()).unwrap_or("");
        if zid.to_lowercase().contains(&q) || purpose.to_lowercase().contains(&q) {
            hits.push(json!({"zone": zid, "name": zid, "canonical_path": z.get("zone_root").cloned().unwrap_or(Value::Null), "real_identity": purpose}));
        }
        if let Some(entries) = z.get("entries").and_then(|v| v.as_array()) {
            for e in entries {
                let g = |k: &str| e.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
                let tags = e.get("tags").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(" ")).unwrap_or_default();
                let hay = format!("{} {} {} {}", g("name"), g("real_identity"), g("canonical_path"), tags).to_lowercase();
                if hay.contains(&q) {
                    let mut obj = e.as_object().cloned().unwrap_or_default();
                    obj.insert("zone".into(), Value::String(zid.to_string()));
                    hits.push(Value::Object(obj));
                }
            }
        }
    }
    hits
}

pub fn audit_manifest(manifest: &Value) -> Value {
    let mut issues: Vec<String> = Vec::new();
    let mut known: Vec<String> = Vec::new();
    if let Some(zs) = manifest.get("zones").and_then(|v| v.as_array()) {
        for z in zs {
            let zroot_s = z.get("zone_root").and_then(|v| v.as_str()).unwrap_or("");
            let zroot = Path::new(zroot_s);
            known.push(zroot_s.to_lowercase());
            if !zroot.exists() {
                issues.push(format!("Missing zone root: {zroot_s}"));
            }
            if let Some(entries) = z.get("entries").and_then(|v| v.as_array()) {
                for e in entries {
                    let cpath_s = e.get("canonical_path").and_then(|v| v.as_str()).unwrap_or("");
                    let cpath = Path::new(cpath_s);
                    known.push(cpath_s.to_lowercase());
                    if e.get("ai_forbidden").and_then(|v| v.as_bool()).unwrap_or(false) {
                        issues.push(format!("Forbidden alias exposed as canonical entry: {cpath_s}"));
                    }
                    if !cpath.exists() {
                        issues.push(format!("Missing canonical path: {cpath_s}"));
                    }
                }
            }
        }
    }
    if let Some(roots) = manifest.get("managed_roots").and_then(|v| v.as_array()) {
        for rs in roots {
            let root_s = rs.as_str().unwrap_or("");
            let rpath = Path::new(root_s);
            if !rpath.is_dir() {
                continue;
            }
            let mut children: Vec<PathBuf> = fs::read_dir(rpath).map(|rd| rd.flatten().map(|e| e.path()).collect()).unwrap_or_default();
            children.sort();
            for child in children {
                if !child.is_dir() {
                    continue;
                }
                let name = child.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
                if SYSTEM_IGNORE.contains(&name.as_str()) || name.starts_with('.') {
                    continue;
                }
                if is_reparse_point(&child) {
                    match fs::canonicalize(&child) {
                        Ok(target) => {
                            let cs = clean_path(&child);
                            let ts = clean_path(&target);
                            let cd = cs.chars().next().map(|c| c.to_ascii_lowercase());
                            let td = ts.chars().next().map(|c| c.to_ascii_lowercase());
                            if cd != td {
                                issues.push(format!("Cross-drive symlink/junction detected: {} -> {}", cs, ts));
                            }
                        }
                        Err(_) => issues.push(format!("Dangling symlink/junction detected: {}", clean_path(&child))),
                    }
                }
                let cl = clean_path(&child).to_lowercase();
                let cl2 = child.to_string_lossy().to_lowercase();
                if !known.contains(&cl) && !known.contains(&cl2) {
                    issues.push(format!("Unregistered top-level directory: {}", clean_path(&child)));
                }
            }
        }
    }
    json!({"ok": issues.is_empty(), "issues": issues})
}

pub fn install_zone_shim(shim_dir: &Path, manifest_path: &Path) -> std::io::Result<PathBuf> {
    fs::create_dir_all(shim_dir)?;
    let cmd = shim_dir.join("zone.cmd");
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("baw.exe"));
    let content = format!(
        "@echo off\r\nchcp 65001 >nul\r\n\"{}\" zone --manifest \"{}\" %*\r\n",
        exe.to_string_lossy(),
        manifest_path.to_string_lossy()
    );
    fs::write(&cmd, content)?;
    Ok(cmd)
}

fn opt_val(args: &[String], i: &mut usize) -> Option<String> {
    if *i + 1 < args.len() {
        *i += 1;
        Some(args[*i].clone())
    } else {
        None
    }
}

pub fn run(args: &[String]) -> i32 {
    let mut manifest_opt: Option<String> = None;
    let mut state_opt: Option<PathBuf> = None;
    let mut positional: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--manifest" => manifest_opt = opt_val(args, &mut i),
            "--state-dir" => state_opt = opt_val(args, &mut i).map(PathBuf::from),
            s if s.starts_with("--") => positional.push(s.to_string()),
            s => positional.push(s.to_string()),
        }
        i += 1;
    }
    let state_dir = state_opt.map(|p| abs(&p)).unwrap_or_else(default_state_dir);
    let cmd = positional.first().cloned().unwrap_or_default();
    if cmd.is_empty() {
        eprintln!("[ERR] usage: baw zone [--manifest PATH] [--state-dir DIR] <init|tree|find|cards|audit>");
        return 2;
    }

    if cmd == "init" {
        let mut hot_root = String::new();
        let mut cold_root = String::new();
        let mut mode = "register-only".to_string();
        let mut dry_run = false;
        let mut shim_dir = String::new();
        let mut j = 1;
        while j < positional.len() {
            match positional[j].as_str() {
                "--hot-root" => {
                    if j + 1 < positional.len() {
                        j += 1;
                        hot_root = positional[j].clone();
                    }
                }
                "--cold-root" => {
                    if j + 1 < positional.len() {
                        j += 1;
                        cold_root = positional[j].clone();
                    }
                }
                "--mode" => {
                    if j + 1 < positional.len() {
                        j += 1;
                        mode = positional[j].clone();
                    }
                }
                "--install-shim" => {
                    if j + 1 < positional.len() {
                        j += 1;
                        shim_dir = positional[j].clone();
                    }
                }
                "--dry-run" => dry_run = true,
                _ => {}
            }
            j += 1;
        }
        if mode != "register-only" && mode != "scaffold" {
            eprintln!("[ERR] invalid --mode: {mode} (expected register-only|scaffold)");
            return 2;
        }
        let (dhot, dcold) = resolve_default_roots(&detect_fixed_drives(), &home_dir());
        let hot = if hot_root.is_empty() { dhot } else { PathBuf::from(hot_root) };
        let cold = if cold_root.is_empty() { dcold } else { PathBuf::from(cold_root) };
        let mut res = match init_zones(&hot, &cold, &mode, dry_run, Some(&state_dir)) {
            Ok(result) => result,
            Err(error) => {
                eprintln!("[ERR] zone init failed: {error}");
                return 1;
            }
        };
        if !shim_dir.is_empty() && !dry_run {
            let mp = res.get("manifest_path").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let shim = match install_zone_shim(Path::new(&shim_dir), Path::new(&mp)) {
                Ok(path) => path,
                Err(error) => {
                    eprintln!("[ERR] Could not install zone shim: {error}");
                    return 1;
                }
            };
            res.as_object_mut().map(|m| m.insert("shim".into(), Value::String(shim.to_string_lossy().to_string())));
        }
        println!("{}", serde_json::to_string_pretty(&res).unwrap_or_default());
        return 0;
    }

    let manifest_path: PathBuf = match manifest_opt {
        Some(m) => PathBuf::from(m),
        None => {
            let from_cfg = read_text_lossy(&state_dir.join("config.json"))
                .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                .and_then(|v| v.get("manifest_path").and_then(|x| x.as_str()).map(PathBuf::from));
            from_cfg.unwrap_or_else(|| home_dir().join("AIWorkspace").join("10_AI_ZONES").join("asset-tree.json"))
        }
    };
    if !manifest_path.is_file() {
        eprintln!("[ERR] Manifest not found: {}", manifest_path.to_string_lossy());
        return 1;
    }
    let Some(text) = read_text_lossy(&manifest_path) else {
        eprintln!("[ERR] Manifest not readable: {}", manifest_path.to_string_lossy());
        return 1;
    };
    let Ok(data) = serde_json::from_str::<Value>(&text) else {
        eprintln!("[ERR] Manifest is not valid JSON: {}", manifest_path.to_string_lossy());
        return 1;
    };

    match cmd.as_str() {
        "tree" => {
            if let Some(zs) = data.get("zones").and_then(|v| v.as_array()) {
                for z in zs {
                    println!("[{}] ({}) {}", z.get("id").and_then(|v| v.as_str()).unwrap_or(""), z.get("tier").and_then(|v| v.as_str()).unwrap_or(""), z.get("zone_root").and_then(|v| v.as_str()).unwrap_or(""));
                    if let Some(entries) = z.get("entries").and_then(|v| v.as_array()) {
                        for e in entries {
                            println!("  - {}: {}", e.get("name").and_then(|v| v.as_str()).unwrap_or(""), e.get("canonical_path").and_then(|v| v.as_str()).unwrap_or(""));
                        }
                    }
                }
            }
            0
        }
        "find" => {
            let query = positional.get(1).cloned().unwrap_or_default();
            for h in find_entries(&data, &query) {
                println!("[{}] {} -> {}", h.get("zone").and_then(|v| v.as_str()).unwrap_or(""), h.get("name").and_then(|v| v.as_str()).unwrap_or(""), h.get("canonical_path").and_then(|v| v.as_str()).unwrap_or(""));
            }
            0
        }
        "cards" => {
            match generate_cards(&manifest_path) {
                Ok(written) => {
                    println!("[OK] Regenerated {} markdown card(s).", written.len());
                    0
                }
                Err(error) => {
                    eprintln!("[ERR] {error}");
                    1
                }
            }
        }
        "audit" => {
            let res = audit_manifest(&data);
            if res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
                println!("[OK] Zone audit passed: 0 issues.");
                0
            } else {
                let issues = res.get("issues").and_then(|v| v.as_array()).cloned().unwrap_or_default();
                println!("[WARN] Zone audit found {} issue(s):", issues.len());
                for it in &issues {
                    println!("  - {}", it.as_str().unwrap_or(""));
                }
                1
            }
        }
        other => {
            eprintln!("[ERR] unknown zone subcommand: {other}");
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_base(name: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!("baw-zone-{}-{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let _ = fs::create_dir_all(&base);
        base
    }

    #[test]
    fn default_roots_single_c_vs_multi_drive() {
        let home = Path::new(r"C:\Users\<user>");
        let (h, c) = resolve_default_roots(&["C".to_string()], home);
        assert_eq!(h, home.join("AIWorkspace"));
        assert_eq!(c, h);
        let (h2, c2) = resolve_default_roots(&["C".to_string(), "D".to_string(), "E".to_string()], home);
        assert_eq!(h2, PathBuf::from(r"D:\"));
        assert_eq!(c2, PathBuf::from(r"E:\"));
    }

    #[test]
    fn register_only_lists_existing_dirs_and_writes_state() {
        let base = tmp_base("reg");
        let hot = base.join("D");
        let cold = base.join("E");
        fs::create_dir_all(hot.join("Projects")).unwrap();
        fs::create_dir_all(hot.join("Windows")).unwrap();
        fs::create_dir_all(hot.join(".hidden")).unwrap();
        fs::create_dir_all(hot.join("10_AI_ZONES")).unwrap();
        fs::create_dir_all(&cold).unwrap();
        let state = base.join("state");
        let res = init_zones(&hot, &cold, "register-only", false, Some(&state)).unwrap();
        assert_eq!(res["dry_run"], json!(false));
        let mp = PathBuf::from(res["manifest_path"].as_str().unwrap());
        assert!(mp.is_file());
        let data: Value = serde_json::from_str(&fs::read_to_string(&mp).unwrap()).unwrap();
        let names: Vec<String> = data["zones"][0]["entries"].as_array().unwrap().iter().map(|e| e["name"].as_str().unwrap().to_string()).collect();
        assert!(names.contains(&"Projects".to_string()));
        assert!(!names.contains(&"Windows".to_string()));
        assert!(!names.contains(&".hidden".to_string()));
        assert!(!names.contains(&"10_AI_ZONES".to_string()));
        assert!(hot.join("Projects").is_dir(), "register-only must never move files");
        let cfg: Value = serde_json::from_str(&fs::read_to_string(state.join("config.json")).unwrap()).unwrap();
        assert_eq!(cfg["root_map"], res["root_map"]);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn scaffold_dry_run_creates_nothing() {
        let base = tmp_base("dry");
        let hot = base.join("D");
        let cold = base.join("E");
        let res = init_zones(&hot, &cold, "scaffold", true, None).unwrap();
        assert_eq!(res["zone_count"], json!(7));
        assert!(!hot.join("20_PROJECTS").exists());
        assert!(!cold.join("90_ARCHIVE").exists());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn init_reports_state_write_failures() {
        let base = tmp_base("state-error");
        let hot = base.join("D");
        let state_file = base.join("state-file");
        fs::write(&state_file, "not a directory").unwrap();
        let result = init_zones(&hot, &hot, "register-only", false, Some(&state_file));
        assert!(result.unwrap_err().contains("Could not create"), "state write failure must be returned");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn invalid_config_is_preserved_and_reported() {
        let base = tmp_base("config-error");
        let state = base.join("state");
        fs::create_dir_all(&state).unwrap();
        fs::write(state.join("config.json"), "{invalid").unwrap();
        let result = save_state_config(&state, &[("root_map", "test".into())]);
        assert!(result.unwrap_err().contains("Invalid"), "invalid config must not be silently overwritten");
        assert_eq!(fs::read_to_string(state.join("config.json")).unwrap(), "{invalid");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn audit_clean_then_flags_stray_dir() {
        let base = tmp_base("audit");
        let hot = base.join("D");
        let cold = base.join("E");
        fs::create_dir_all(&hot).unwrap();
        fs::create_dir_all(&cold).unwrap();
        let res = init_zones(&hot, &cold, "scaffold", false, None).unwrap();
        let mp = PathBuf::from(res["manifest_path"].as_str().unwrap());
        let data: Value = serde_json::from_str(&fs::read_to_string(&mp).unwrap()).unwrap();
        let clean = audit_manifest(&data);
        assert_eq!(clean["ok"], json!(true), "clean tree should pass: {}", clean);
        let stray = hot.join("StrayDir");
        fs::create_dir_all(&stray).unwrap();
        let dirty = audit_manifest(&data);
        assert_eq!(dirty["ok"], json!(false));
        let issues = dirty["issues"].to_string();
        assert!(issues.contains("Unregistered top-level directory"), "{issues}");
        fs::remove_dir_all(&stray).unwrap();
        assert_eq!(audit_manifest(&data)["ok"], json!(true));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn find_entries_matches_zone_and_entries() {
        let base = tmp_base("find");
        let hot = base.join("D");
        let cold = base.join("E");
        fs::create_dir_all(&hot).unwrap();
        fs::create_dir_all(&cold).unwrap();
        let res = init_zones(&hot, &cold, "scaffold", false, None).unwrap();
        let data: Value = serde_json::from_str(&fs::read_to_string(res["manifest_path"].as_str().unwrap()).unwrap()).unwrap();
        let hits = find_entries(&data, "archive");
        assert!(!hits.is_empty());
        let _ = fs::remove_dir_all(&base);
    }
}
