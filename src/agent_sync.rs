//! Multi-Coding-Agent rule synchronizer with idempotent markers & one-click rollback.
use crate::util::*;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

pub const BEGIN_MARKER: &str = "<!-- BEGIN:better-ai-windows -->";
pub const END_MARKER: &str = "<!-- END:better-ai-windows -->";
pub const CANDIDATE_CLIS: [&str; 11] = ["zone", "es", "rg", "fd", "jq", "fzf", "bat", "7z", "uv", "gh", "scoop"];
const TEMPLATE_FALLBACK: &str = include_str!("../templates/agent-snippet.md");

#[derive(Clone, Debug)]
pub struct Target {
    pub name: String,
    pub path: PathBuf,
}

/// Find the managed block byte range (start of BEGIN marker .. end of END marker).
fn find_block(text: &str) -> Option<(usize, usize)> {
    let s = text.find(BEGIN_MARKER)?;
    let e_rel = text[s..].find(END_MARKER)?;
    Some((s, s + e_rel + END_MARKER.len()))
}

pub fn merge_managed_block(existing: &str, block_body: &str) -> String {
    let eol = if existing.contains("\r\n") { "\r\n" } else { "\n" };
    let clean_body = block_body.trim().replace("\r\n", "\n").replace('\n', eol);
    let managed = format!("{BEGIN_MARKER}{eol}{clean_body}{eol}{END_MARKER}");
    if let Some((s, e)) = find_block(existing) {
        return format!("{}{}{}", &existing[..s], managed, &existing[e..]);
    }
    if existing.is_empty() {
        return format!("{managed}{eol}");
    }
    let sep: &str = if existing.ends_with('\n') { eol } else { "" };
    let double = format!("{eol}{eol}");
    let actual_sep = if sep.is_empty() { double.as_str() } else { sep };
    format!("{existing}{actual_sep}{managed}{eol}")
}

pub fn strip_managed_block(existing: &str) -> (String, bool) {
    let Some((s, e)) = find_block(existing) else {
        return (existing.to_string(), false);
    };
    let eol = if existing.contains("\r\n") { "\r\n" } else { "\n" };
    let mut before = &existing[..s];
    let mut after = &existing[e..];
    let dbl = format!("{eol}{eol}");
    if before.ends_with(dbl.as_str()) || (before.ends_with(eol) && after.trim().is_empty()) {
        before = &before[..before.len() - eol.len()];
    }
    if let Some(rest) = after.strip_prefix(eol) {
        after = rest;
    }
    let result = if !before.is_empty() && !after.is_empty() {
        if !before.ends_with(eol) {
            format!("{before}{eol}{after}")
        } else {
            format!("{before}{after}")
        }
    } else if !before.is_empty() {
        if before.ends_with(eol) {
            before.to_string()
        } else {
            format!("{before}{eol}")
        }
    } else {
        after.trim_start_matches(['\r', '\n']).to_string()
    };
    (result, true)
}

pub fn detect_agent_targets(home: &Path, workspace: Option<&Path>, custom_files: &[PathBuf], exclude: &[String]) -> Vec<Target> {
    let mut excluded: Vec<String> = Vec::new();
    for item in exclude {
        for part in item.split(',') {
            let tok = part.trim().to_lowercase();
            if !tok.is_empty() {
                excluded.push(tok);
            }
        }
    }
    let ex = |n: &str| excluded.iter().any(|x| x == n);
    let mut targets = Vec::new();
    let candidates = [
        ("claude", home.join(".claude"), home.join(".claude").join("CLAUDE.md")),
        ("gemini", home.join(".gemini"), home.join(".gemini").join("GEMINI.md")),
        ("codex", home.join(".codex"), home.join(".codex").join("AGENTS.md")),
        ("dsh", home.join(".dsh"), home.join(".dsh").join("AGENTS.md")),
    ];
    for (name, marker_dir, rule_file) in candidates {
        if ex(name) {
            continue;
        }
        if marker_dir.exists() || rule_file.exists() {
            targets.push(Target { name: name.to_string(), path: rule_file });
        }
    }
    if !ex("cursor") {
        if let Some(ws) = workspace {
            if ws.join(".cursor").exists() {
                targets.push(Target { name: "cursor".into(), path: ws.join(".cursor").join("rules").join("better-ai-windows.mdc") });
            }
        }
    }
    for (idx, cpath) in custom_files.iter().enumerate() {
        let cname = format!("custom-{}", idx + 1);
        if !ex(&cname) {
            targets.push(Target { name: cname, path: std::path::absolute(cpath).unwrap_or_else(|_| cpath.clone()) });
        }
    }
    targets
}

fn template_text() -> String {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("templates").join("agent-snippet.md"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("templates").join("agent-snippet.md"));
            if let Some(p) = dir.parent() {
                candidates.push(p.join("templates").join("agent-snippet.md"));
            }
        }
    }
    for c in candidates {
        if let Some(t) = read_text_lossy(&c) {
            return t;
        }
    }
    TEMPLATE_FALLBACK.to_string()
}

pub fn render_snippet(root_map: &str, scoop_dir: &str, clis: &[String]) -> String {
    let tpl = template_text();
    let clis_s = clis.iter().map(|c| format!("`{c}`")).collect::<Vec<_>>().join(", ");
    let root = if root_map.is_empty() { "(not configured yet)" } else { root_map };
    let scoop = if scoop_dir.is_empty() { r"%USERPROFILE%\scoop" } else { scoop_dir };
    tpl.replace("{root_map}", root).replace("{scoop_dir}", scoop).replace("{clis}", &clis_s)
}

pub fn sync_agents(targets: &[Target], snippet: &str, backup_root: &Path, dry_run: bool) -> Result<Value, String> {
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S%.6f").to_string();
    let bdir = backup_root.join(&stamp);
    let mut entries: Vec<Value> = Vec::new();
    let mut skipped: Vec<String> = Vec::new();
    let mut planned = Vec::new();
    for (idx, t) in targets.iter().enumerate() {
        let existed = t.path.is_file();
        let old_bytes = if existed {
            match fs::read(&t.path) {
                Ok(bytes) => match String::from_utf8(bytes.clone()) {
                    Ok(s) => (s, bytes),
                    Err(_) => {
                        skipped.push(t.path.to_string_lossy().to_string());
                        continue;
                    }
                },
                Err(error) => return Err(format!("Could not read {}: {error}", t.path.display())),
            }
        } else {
            (String::new(), Vec::new())
        };
        let new = merge_managed_block(&old_bytes.0, snippet);
        let mut backup_rel = String::new();
        if existed {
            let fname = t.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            backup_rel = format!("{:02}-{}-{}.bak", idx, t.name, fname);
        }
        planned.push((t, existed, old_bytes.1, new.into_bytes(), backup_rel));
    }
    if !dry_run && !planned.is_empty() {
        fs::create_dir_all(&bdir).map_err(|e| format!("Could not create backup directory {}: {e}", bdir.display()))?;
        for (t, existed, old, _, backup_rel) in &planned {
            if *existed {
                fs::write(bdir.join(backup_rel), old)
                    .map_err(|e| format!("Could not back up {}: {e}", t.path.display()))?;
            }
        }
    }
    let mut applied: Vec<(PathBuf, bool, Vec<u8>)> = Vec::new();
    for (t, existed, old, new, backup_rel) in planned {
        if !dry_run {
            let result = (|| {
                if let Some(parent) = t.path.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::write(&t.path, &new)
            })();
            if let Err(error) = result {
                let restore_error = if existed {
                    fs::write(&t.path, &old).err()
                } else {
                    fs::remove_file(&t.path).err().filter(|e| e.kind() != std::io::ErrorKind::NotFound)
                };
                let mut errors = vec![format!("Could not write {}: {error}", t.path.display())];
                if let Some(restore_error) = restore_error {
                    errors.push(format!("Could not restore {}: {restore_error}", t.path.display()));
                }
                for (path, was_present, original) in applied.into_iter().rev() {
                    let rollback = if was_present { fs::write(&path, original) } else { fs::remove_file(&path) };
                    if let Err(rollback_error) = rollback {
                        errors.push(format!("Could not roll back {}: {rollback_error}", path.display()));
                    }
                }
                return Err(errors.join("; "));
            }
            applied.push((t.path.clone(), existed, old));
        }
        entries.push(json!({"name": t.name, "target": t.path.to_string_lossy(), "existed": existed, "backup_file": backup_rel}));
    }
    if !dry_run && !entries.is_empty() {
        let manifest = json!({"timestamp": stamp, "entries": entries});
        let text = serde_json::to_string_pretty(&manifest).map_err(|e| format!("Could not serialize agent-sync backup manifest: {e}"))?;
        if let Err(error) = fs::write(bdir.join("manifest.json"), format!("{text}\n")) {
            let mut errors = vec![format!("Could not write backup manifest: {error}")];
            for (path, existed, original) in applied.into_iter().rev() {
                let rollback = if existed { fs::write(&path, original) } else { fs::remove_file(&path) };
                if let Err(rollback_error) = rollback {
                    errors.push(format!("Could not roll back {}: {rollback_error}", path.display()));
                }
            }
            return Err(errors.join("; "));
        }
    }
    let targets_out: Vec<String> = entries.iter().map(|e| e.get("target").and_then(|v| v.as_str()).unwrap_or("").to_string()).collect();
    Ok(json!({
        "dry_run": dry_run,
        "backup_id": if !dry_run && !entries.is_empty() { stamp } else { String::new() },
        "updated_count": entries.len(),
        "targets": targets_out,
        "skipped": skipped,
        "skipped_count": skipped.len(),
    }))
}

pub fn rollback_sync(backup_root: &Path, backup_id: &str, hard_restore: bool) -> Value {
    let backup_root = std::path::absolute(backup_root).unwrap_or_else(|_| backup_root.to_path_buf());
    if !backup_root.is_dir() {
        return json!({"restored_count": 0, "error": format!("Backup root not found: {}", backup_root.to_string_lossy())});
    }
    let bdir: PathBuf;
    if backup_id == "latest" {
        let mut dirs: Vec<PathBuf> = fs::read_dir(&backup_root)
            .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_dir() && p.join("manifest.json").is_file()).collect())
            .unwrap_or_default();
        dirs.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
        match dirs.last() {
            Some(d) => bdir = d.clone(),
            None => return json!({"restored_count": 0, "error": "No valid backup manifests found."}),
        }
    } else {
        if backup_id.contains('/') || backup_id.contains('\\') || backup_id.contains("..") || Path::new(backup_id).is_absolute() {
            return json!({"restored_count": 0, "error": format!("Invalid backup_id: {backup_id}")});
        }
        let cand = std::path::absolute(backup_root.join(backup_id)).unwrap_or_else(|_| backup_root.join(backup_id));
        if cand.parent() != Some(backup_root.as_path()) {
            return json!({"restored_count": 0, "error": format!("Invalid backup_id outside backup root: {backup_id}")});
        }
        bdir = cand;
    }
    let mfile = bdir.join("manifest.json");
    if !mfile.is_file() {
        return json!({"restored_count": 0, "error": format!("Manifest missing: {}", mfile.to_string_lossy())});
    }
    let Some(text) = read_text_lossy(&mfile) else {
        return json!({"restored_count": 0, "error": format!("Could not read manifest: {}", mfile.display())});
    };
    let data: Value = match serde_json::from_str(&text) {
        Ok(data) => data,
        Err(error) => return json!({"restored_count": 0, "error": format!("Invalid manifest {}: {error}", mfile.display())}),
    };
    let Some(entries) = data.get("entries").and_then(|v| v.as_array()) else {
        return json!({"restored_count": 0, "error": format!("Manifest has no entries array: {}", mfile.display())});
    };
    let mut restored = 0u32;
    let mut errors = Vec::new();
    for entry in entries {
            let target = entry.get("target").and_then(|v| v.as_str()).unwrap_or("");
            if target.is_empty() {
                errors.push("Manifest entry has no target path".to_string());
                continue;
            }
            let tpath = Path::new(target);
            let existed = entry.get("existed").and_then(|v| v.as_bool()).unwrap_or(false);
            if hard_restore {
                if existed {
                    let backup_file = entry.get("backup_file").and_then(|v| v.as_str()).unwrap_or("");
                    let backup_path = Path::new(backup_file);
                    if backup_file.is_empty()
                        || backup_path.components().count() != 1
                        || !backup_path.components().all(|c| matches!(c, std::path::Component::Normal(_)))
                    {
                        errors.push(format!("Invalid backup file path in manifest for {}", tpath.display()));
                        continue;
                    }
                    let bak = bdir.join(backup_path);
                    if !bak.is_file() {
                        errors.push(format!("Backup file missing: {}", bak.display()));
                        continue;
                    }
                    if let Some(p) = tpath.parent() {
                        if let Err(error) = fs::create_dir_all(p) {
                            errors.push(format!("Could not create {}: {error}", p.display()));
                            continue;
                        }
                    }
                    match fs::copy(&bak, tpath) {
                        Ok(_) => restored += 1,
                        Err(error) => errors.push(format!("Could not restore {}: {error}", tpath.display())),
                    }
                } else if tpath.is_file() && fs::remove_file(tpath).is_ok() {
                    restored += 1;
                } else if tpath.is_file() {
                    errors.push(format!("Could not remove {}", tpath.display()));
                }
                continue;
            }
            // Default non-destructive rollback: strip only the managed block so post-sync user edits survive.
            if !tpath.is_file() {
                continue;
            }
            let current = match fs::read(tpath) {
                Ok(bytes) => match String::from_utf8(bytes) {
                    Ok(s) => s,
                    Err(_) => continue, // non-UTF-8: leave untouched
                },
                Err(error) => {
                    errors.push(format!("Could not read {}: {error}", tpath.display()));
                    continue;
                }
            };
            let (stripped, found) = strip_managed_block(&current);
            if !found {
                continue;
            }
            if stripped.trim().is_empty() && !existed {
                if let Err(error) = fs::remove_file(tpath) {
                    errors.push(format!("Could not remove {}: {error}", tpath.display()));
                    continue;
                }
            } else {
                if let Err(error) = fs::write(tpath, stripped.as_bytes()) {
                    errors.push(format!("Could not write {}: {error}", tpath.display()));
                    continue;
                }
            }
            restored += 1;
    }
    let bname = bdir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    json!({"backup_id": bname, "restored_count": restored, "mode": if hard_restore { "hard-restore" } else { "strip-block" }, "errors": errors})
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
    let mut state_dir: PathBuf = default_state_dir();
    let mut sub = String::new();
    let mut root_map = String::new();
    let mut scoop_dir = String::new();
    let mut workspace = String::new();
    let mut customs: Vec<PathBuf> = Vec::new();
    let mut excludes: Vec<String> = Vec::new();
    let mut backup_root_opt = String::new();
    let mut backup_id = "latest".to_string();
    let mut dry_run = false;
    let mut hard_restore = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--state-dir" => state_dir = opt_val(args, &mut i).map(PathBuf::from).unwrap_or(state_dir),
            "--root-map" => root_map = opt_val(args, &mut i).unwrap_or_default(),
            "--scoop-dir" => scoop_dir = opt_val(args, &mut i).unwrap_or_default(),
            "--workspace" => workspace = opt_val(args, &mut i).unwrap_or_default(),
            "--custom-file" => {
                if let Some(v) = opt_val(args, &mut i) {
                    customs.push(PathBuf::from(v));
                }
            }
            "--exclude" => {
                if let Some(v) = opt_val(args, &mut i) {
                    excludes.push(v);
                }
            }
            "--backup-root" => backup_root_opt = opt_val(args, &mut i).unwrap_or_default(),
            "--backup-id" => backup_id = opt_val(args, &mut i).unwrap_or_else(|| "latest".into()),
            "--dry-run" => dry_run = true,
            "--hard-restore" => hard_restore = true,
            s if s.starts_with("--") => {}
            s => {
                if sub.is_empty() {
                    sub = s.to_string();
                }
            }
        }
        i += 1;
    }
    let state_dir = std::path::absolute(&state_dir).unwrap_or(state_dir);
    let broot = if backup_root_opt.is_empty() { state_dir.join("backups").join("agent-sync") } else { PathBuf::from(backup_root_opt) };

    match sub.as_str() {
        "sync" => {
            let cfg: Value = read_text_lossy(&state_dir.join("config.json")).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
            let ws = if workspace.is_empty() { None } else { Some(std::path::absolute(Path::new(&workspace)).unwrap_or_else(|_| PathBuf::from(&workspace))) };
            let targets = detect_agent_targets(&home_dir(), ws.as_deref(), &customs, &excludes);
            let installed: Vec<String> = CANDIDATE_CLIS.iter().filter(|c| which(c).is_some()).map(|c| c.to_string()).collect();
            let clis: Vec<String> = if installed.is_empty() { CANDIDATE_CLIS.iter().map(|c| c.to_string()).collect() } else { installed };
            let rm = if !root_map.is_empty() { root_map } else { cfg.get("root_map").and_then(|v| v.as_str()).unwrap_or("").to_string() };
            let sd = if !scoop_dir.is_empty() { scoop_dir } else { cfg.get("scoop_dir").and_then(|v| v.as_str()).unwrap_or("").to_string() };
            let snippet = render_snippet(&rm, &sd, &clis);
            let res = match sync_agents(&targets, &snippet, &broot, dry_run) {
                Ok(result) => result,
                Err(error) => {
                    eprintln!("[ERR] agent-sync failed: {error}");
                    return 1;
                }
            };
            println!("{}", serde_json::to_string_pretty(&res).unwrap_or_default());
            0
        }
        "rollback" => {
            let res = rollback_sync(&broot, &backup_id, hard_restore);
            println!("{}", serde_json::to_string_pretty(&res).unwrap_or_default());
            if res.get("error").is_some() || res.get("errors").and_then(|v| v.as_array()).is_some_and(|v| !v.is_empty()) { 1 } else { 0 }
        }
        other => {
            eprintln!("[ERR] usage: baw agent-sync [--state-dir DIR] <sync|rollback> [...]  (unknown: {other})");
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_base(name: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!("baw-sync-{}-{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let _ = fs::create_dir_all(&base);
        base
    }

    #[test]
    fn merge_managed_block_is_idempotent_and_preserves_user_content() {
        let existing = "# My rules\n\nKeep this line.\n";
        let once = merge_managed_block(existing, "snippet body\nline two");
        assert!(once.contains(BEGIN_MARKER) && once.contains(END_MARKER));
        assert!(once.contains("Keep this line."));
        assert!(once.contains("snippet body"));
        let twice = merge_managed_block(&once, "snippet body\nline two");
        assert_eq!(once, twice, "merging twice must be idempotent");
        let updated = merge_managed_block(&once, "brand new body");
        assert!(updated.contains("brand new body"));
        assert!(!updated.contains("snippet body"));
        assert!(updated.contains("Keep this line."));
        assert_eq!(updated.matches(BEGIN_MARKER).count(), 1);
    }

    #[test]
    fn strip_managed_block_round_trips() {
        let existing = "hello\nworld\n";
        let merged = merge_managed_block(existing, "body");
        let (stripped, found) = strip_managed_block(&merged);
        assert!(found);
        assert!(!stripped.contains(BEGIN_MARKER));
        assert!(stripped.contains("hello"));
        assert!(stripped.contains("world"));
        assert_eq!(strip_managed_block("plain"), ("plain".to_string(), false));
    }

    #[test]
    fn sync_and_hard_rollback_restores_existing_and_removes_created() {
        let base = tmp_base("hard");
        let existing = base.join("home").join(".dsh").join("AGENTS.md");
        fs::create_dir_all(existing.parent().unwrap()).unwrap();
        fs::write(&existing, "# old rules\n").unwrap();
        let created = base.join("home").join(".claude").join("CLAUDE.md");
        let targets = vec![
            Target { name: "claude".into(), path: created.clone() },
            Target { name: "dsh".into(), path: existing.clone() },
        ];
        let broot = base.join("backups");
        let res = sync_agents(&targets, "managed snippet", &broot, false).unwrap();
        assert_eq!(res["updated_count"], json!(2));
        assert!(created.is_file() && fs::read_to_string(&created).unwrap().contains(BEGIN_MARKER));
        let merged = fs::read_to_string(&existing).unwrap();
        assert!(merged.contains("managed snippet") && merged.contains("# old rules"));
        let rb = rollback_sync(&broot, "latest", true);
        assert_eq!(rb["restored_count"], json!(2), "{rb}");
        assert!(!created.exists());
        assert_eq!(fs::read_to_string(&existing).unwrap(), "# old rules\n");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn default_rollback_keeps_post_sync_user_edits() {
        let base = tmp_base("soft");
        let target = base.join("AGENTS.md");
        fs::write(&target, "base rules\n").unwrap();
        let targets = vec![Target { name: "dsh".into(), path: target.clone() }];
        let broot = base.join("backups");
        let res = sync_agents(&targets, "managed snippet", &broot, false).unwrap();
        assert_eq!(res["updated_count"], json!(1));
        let mut s = fs::read_to_string(&target).unwrap();
        s.push_str("user edit after sync\n");
        fs::write(&target, &s).unwrap();
        let rb = rollback_sync(&broot, "latest", false);
        assert_eq!(rb["restored_count"], json!(1));
        let after = fs::read_to_string(&target).unwrap();
        assert!(after.contains("user edit after sync"));
        assert!(!after.contains(BEGIN_MARKER));
        assert!(after.contains("base rules"));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn dry_run_writes_nothing() {
        let base = tmp_base("dry");
        let target = base.join("CLAUDE.md");
        let targets = vec![Target { name: "claude".into(), path: target.clone() }];
        let broot = base.join("backups");
        let res = sync_agents(&targets, "managed snippet", &broot, true).unwrap();
        assert_eq!(res["updated_count"], json!(1));
        assert_eq!(res["backup_id"], json!(""));
        assert!(!target.exists());
        assert!(!broot.exists());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn backup_failure_leaves_agent_rules_unchanged() {
        let base = tmp_base("backup-error");
        let target = base.join("CLAUDE.md");
        fs::write(&target, "original rules\n").unwrap();
        let backup_root = base.join("backup-file");
        fs::write(&backup_root, "not a directory").unwrap();
        let result = sync_agents(
            &[Target { name: "claude".into(), path: target.clone() }],
            "managed snippet",
            &backup_root,
            false,
        );
        assert!(result.unwrap_err().contains("Could not create backup directory"));
        assert_eq!(fs::read_to_string(&target).unwrap(), "original rules\n");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn rollback_reports_invalid_manifest_without_mutating_targets() {
        let base = tmp_base("invalid-manifest");
        let bdir = base.join("backups").join("broken");
        fs::create_dir_all(&bdir).unwrap();
        fs::write(bdir.join("manifest.json"), "{invalid").unwrap();
        let result = rollback_sync(&base.join("backups"), "broken", true);
        assert_eq!(result["restored_count"], json!(0));
        assert!(result["error"].as_str().unwrap().contains("Invalid manifest"));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn hard_rollback_reports_missing_backup_file() {
        let base = tmp_base("missing-backup");
        let backup_root = base.join("backups");
        let bdir = backup_root.join("missing");
        fs::create_dir_all(&bdir).unwrap();
        let target = base.join("CLAUDE.md");
        fs::write(&target, "updated rules\n").unwrap();
        let manifest = json!({
            "entries": [{
                "target": target,
                "existed": true,
                "backup_file": "CLAUDE.md.bak"
            }]
        });
        fs::write(bdir.join("manifest.json"), serde_json::to_string(&manifest).unwrap()).unwrap();

        let result = rollback_sync(&backup_root, "missing", true);

        assert_eq!(result["restored_count"], json!(0));
        assert!(result["errors"][0].as_str().unwrap().contains("Backup file missing"));
        assert_eq!(fs::read_to_string(&target).unwrap(), "updated rules\n");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn detect_targets_includes_dsh_and_supports_exclude() {
        let base = tmp_base("detect");
        let home = base.join("home");
        fs::create_dir_all(home.join(".dsh")).unwrap();
        fs::write(home.join(".dsh").join("AGENTS.md"), "x").unwrap();
        fs::create_dir_all(home.join(".claude")).unwrap();
        let all = detect_agent_targets(&home, None, &[], &[]);
        let names: Vec<String> = all.iter().map(|t| t.name.clone()).collect();
        assert!(names.contains(&"dsh".to_string()));
        assert!(names.contains(&"claude".to_string()));
        assert!(!names.contains(&"gemini".to_string()));
        let filtered = detect_agent_targets(&home, None, &[], &["dsh".to_string()]);
        assert!(!filtered.iter().any(|t| t.name == "dsh"));
        let _ = fs::remove_dir_all(&base);
    }
    #[test]
    fn non_utf8_rule_file_is_skipped_not_overwritten() {
        // T-010 review: a GBK/ANSI rule file must never be treated as empty and overwritten.
        let base = tmp_base("nonutf8");
        let gbk = base.join("GBK.md");
        let gbk_bytes: Vec<u8> = vec![0xB0, 0xA1, 0x0A];
        fs::write(&gbk, &gbk_bytes).unwrap();
        let ok = base.join("ok.md");
        let targets = vec![Target { name: "gbk".into(), path: gbk.clone() }, Target { name: "ok".into(), path: ok.clone() }];
        let broot = base.join("backups");
        let res = sync_agents(&targets, "managed snippet", &broot, false).unwrap();
        assert_eq!(res["updated_count"], json!(1), "{res}");
        assert_eq!(res["skipped_count"], json!(1), "{res}");
        assert_eq!(fs::read(&gbk).unwrap(), gbk_bytes, "non-UTF-8 rule file must stay byte-identical");
        let ok_text = fs::read_to_string(&ok).unwrap();
        assert!(ok_text.contains(BEGIN_MARKER));
        let _ = fs::remove_dir_all(&base);
    }

}
