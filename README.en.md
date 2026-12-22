# Better AI Windows

[![Platform: Windows 10/11](https://img.shields.io/badge/Platform-Windows%2010%2F11-0078D6.svg)](SKILL.md)
[![Agent-First](https://img.shields.io/badge/Agent--First-Skill%20%2B%20Modules-7C3AED.svg)](SKILL.md)
[![Rust core](https://img.shields.io/badge/Core-Rust%20baw.exe-B7410E.svg)](Cargo.toml)
[![License: MIT](https://img.shields.io/badge/License-MIT-green.svg)](LICENSE)

> **v1.1.1 independent maintenance release**: keeps the full upstream source and changelog while fixing install error handling, Scoop path setup, and rollback previews that could modify settings.
> **Turn any Windows 10/11 PC into a MacBook-grade, Agent-native workstation in one conversation.**
> **Works across**: Claude Code · Antigravity · OpenAI Codex · Cursor · Windsurf · Cline · DeepSeek Harness (DSH)  
> [简体中文 README](README.md)

> **v1.1 (Rust core)**: the four Python helper scripts are retired and merged into **one native binary `baw.exe`** (`doctor` / `zone` / `agent-sync` / `privacy-gate`) — **zero runtime dependencies, no Python required**. OS-level changes still run through the six PowerShell modules (UTF-8 BOM, PS 5.1 & 7 compatible).

---

## One-Sentence Quickstart (Agent-First)

Hand this prompt to **any AI Coding Agent** running on your Windows PC:

```text
Clone and read SKILL.md from https://github.com/pzpyyy/better-windows-for-ai.
First run a read-only doctor check on my Windows PC, ask my preferences, and then upgrade my machine step by step.
```

Or run the read-only doctor check directly from PowerShell (`bootstrap.ps1` looks for `baw.exe` and, if Rust is installed, builds it with `cargo build --release`):

```powershell
git clone https://github.com/pzpyyy/better-windows-for-ai.git
cd better-windows-for-ai
powershell -ExecutionPolicy Bypass -File .\bootstrap.ps1 -DoctorOnly
```

Or grab `baw.exe` from GitHub Releases, drop it at the repo root / on `PATH`, and run:

```powershell
baw doctor            # read-only environment check
baw doctor --json     # machine-readable snapshot
baw --version
```

---

## v1.1.1 Fixes and Improvements

- `doctor` now fails when snapshot or report writes fail and serializes a snapshot only once per run.
- Bootstrap stops on module failures and preserves their exit codes; Scoop setup verifies the active install path and adds Extras only when a selected package needs it.
- Profile and privacy rollback previews report planned actions without applying them.
- Zone and agent-sync operations check backup/write results; Everything, QuickLook, and PowerToys installer failures now propagate instead of reporting success.
- Doctor detects Scoop-installed apps using the configured Scoop directory, including installs outside the default user path.
- The full source and earlier changelog entries remain intact; clone and release links now target this independent repository.
- **Verification**: all 25 Rust unit tests and 12 Windows integration tests pass.

## What's new in v1.1

- **Rust core `baw.exe`**: `doctor` (snapshot + before/after report), `zone` (block-zone asset tree), `agent-sync` (multi-agent rule sync / rollback), `privacy-gate` (anti-leak gate) in a single executable — no Python, no .NET, no Electron.
- **No more "install Python 3.12 first"**: v1.0 required a real Python before doing anything; v1.1 works out of the box (or one `cargo build --release`).
- **CI now runs `cargo test`**: 19 Rust unit tests + 9 integration smoke/integrity checks (PowerShell BOM, docs consistency, real-repo privacy gate).
- **Docs & SKILL switched to `baw <command>`**; the Windows-changing modules (01–04, 06) are unchanged and still reversible.

---

## What It Upgrades

1. **Environment Doctor & Before/After Report (`baw doctor`, `src/doctor.rs`)**: Captures `before.json` / `after.json` snapshots and renders a clean Markdown upgrade comparison report.
2. **User-Space Homebrew + Golden CLI Suite (`scripts/modules/01-cli-scoop.ps1`)**: Zero-UAC Scoop + `rg`, `fd`, `jq`, `fzf`, `bat`, `7z` + non-interactive pager guards (`GIT_PAGER=cat`, `BAT_PAGING=never`).
3. **Millisecond Whole-PC Search (`scripts/modules/02-search-everything.ps1`)**: Everything + `es` CLI (`mdfind` for Windows) — uses full NTFS real-time service when elevated or falls back to zero-UAC folder indexing; `-Restore` removes its autostart entry.
4. **OS Friction Removal (`scripts/modules/03-os-unlock.ps1`)**: Idempotent UTF-8 profiles for both PowerShell 5.1 & PowerShell 7 (with `-Rollback`), plus an inspectable `run-admin-unlock.ps1` (`-WhatIf` / `-Restore`) for Developer Mode, Win32 Long Paths, and the Everything NTFS service.
5. **Optional MacBook Feel (`scripts/modules/04-mac-feel.ps1`)**: Zero-DLL-patching QuickLook (spacebar preview) + Microsoft PowerToys (`winget --scope user`); `-Restore` removes its autostart entry.
6. **Universal Block-Zone Asset Tree (`baw zone`, `src/zone.rs`)**: Disk = Truth asset map (`ROOT_MAP.md` + `asset-tree.json` + `zone` CLI shim), safe `register-only` default, single-`C:`-drive aware (`%USERPROFILE%\AIWorkspace`).
7. **Zero-Side-Effect Privacy Tightening (`scripts/modules/06-privacy-safe.ps1`)**: Optional ad-ID / telemetry tightening with snapshot & `-Restore`. Strictly never touches Firewall, networking, proxies, VPNs, RDP, or GPU drivers.
8. **Multi-Agent Rule Synchronizer (`baw agent-sync`, `src/agent_sync.rs`)**: Safely injects an idempotent marked block (`<!-- BEGIN:better-ai-windows -->`) into `CLAUDE.md`, `GEMINI.md`, `AGENTS.md`, `~/.dsh/AGENTS.md` (DeepSeek Harness), and `.cursor/rules/` with automatic backups and one-click `rollback`.
9. **Anti-Leak Privacy Gate (`baw privacy-gate`, `src/privacy_gate.rs`)**: Scans tracked files and git commit metadata to prevent secrets, real user paths, LAN IPs, or personal emails from ever reaching public repositories.

---

## Verification

```powershell
cargo test
cargo build --release
.\target\release\baw.exe privacy-gate --repo .
```

GitHub Actions is enabled via `.github/workflows/ci.yml`: every push / PR runs `cargo test` (unit + integration, including the privacy gate on this repo) and a read-only `bootstrap.ps1 -DoctorOnly` smoke check on Windows.

## Contributors

- **Hanqing (汉卿)**
- **Gemini**
- **DeepSeek (肥鱼)**

License: [MIT](LICENSE)
