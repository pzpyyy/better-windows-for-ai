# Changelog

## Unreleased

- `doctor` reports snapshot and report write errors and serializes a shared snapshot only once.
- Bootstrap stops and returns the failing module's exit code. CLI setup records the installed Scoop location before installing packages and only adds Extras when requested.
- Profile and privacy rollback previews no longer apply changes.

## v1.1.0 — 2026-12-19

**Rust core — no Python required.**

### Added
- `baw.exe` — single native Rust CLI replacing the four Python helper scripts:
  - `baw doctor` — read-only environment doctor, JSON snapshot, before/after Markdown report (`src/doctor.rs`)
  - `baw zone` — universal block-zone asset tree: `init` (`register-only` / `scaffold`), `tree`, `find`, `cards`, `audit`, `--install-shim` (`src/zone.rs`)
  - `baw agent-sync` — idempotent multi-agent rule sync with backups, non-destructive rollback / `--hard-restore` (`src/agent_sync.rs`)
  - `baw privacy-gate` — dual-layer anti-leak gate over tracked files and git metadata (`src/privacy_gate.rs`)
- 19 Rust unit tests + 9 integration tests (`tests/cli_smoke.rs`: version, real-repo privacy gate, PowerShell BOM integrity, docs/version consistency, doctor JSON shape).
- GitHub Release asset `baw-x86_64-pc-windows-gnu.zip` (and raw `baw.exe`).

### Fixed (from T-010 independent review)
- `privacy-gate`: `user_path_re` / `email_re` are case-insensitive again (`(?i)`), matching the old Python `re.IGNORECASE` — lowercase `c:\users\<real>` and uppercase emails no longer slip through.
- `agent-sync`: a non-UTF-8 (GBK/ANSI) rule file is now skipped and reported (`skipped` / `skipped_count`) instead of being silently treated as empty and overwritten; rollback also leaves non-UTF-8 files untouched.
- `doctor`: `probe_everything_ipc` now requires `es -get-result-count` to exit successfully before trusting stdout.
- Integration tests re-expanded: SKILL mirror equality, CI template equality, PowerShell 5.1 AST parse, privacy red-line tokens, autostart/INI ordering guards, `doctor --report` E2E, `zone --install-shim` E2E; plus regression tests for the two Medium fixes.
- `bootstrap.ps1`: cargo build stderr can no longer raise NativeCommandError under `$ErrorActionPreference = 'Stop'`.

### Changed
- `bootstrap.ps1` no longer looks for Python: it resolves `baw.exe` (repo root → `target\release` → PATH), or builds it with `cargo build --release` when Rust is installed.
- `SKILL.md`, `README.md`, `README.en.md`, `CONTRIBUTING.md`, `templates/agent-snippet.md` now document the `baw <command>` workflow (instead of `python scripts/*.py`).
- CI runs `cargo test` + `cargo build --release` + `baw privacy-gate` + read-only `bootstrap.ps1 -DoctorOnly`.
- `.claude-plugin/plugin.json` → `1.1.0`.

### Removed
- `scripts/doctor.py`, `scripts/privacy-gate.py`, `scripts/modules/05-zone-tree.py`, `scripts/modules/07-agent-sync.py` and the pytest suite (replaced by Rust code + tests).

### Kept
- The six PowerShell modules (01–04, 06) that actually change Windows (Scoop/CLI, Everything, OS unlock, QuickLook/PowerToys, HKCU privacy) are unchanged, UTF-8 BOM, PS 5.1 & 7 compatible, still dry-run/rollback aware.

## v1.0.0 — 2026-12-18

Initial public release: Skill-First + 7 deterministic modules (doctor / cli-scoop / search-everything / os-unlock / mac-feel / zone-tree / privacy-safe / agent-sync / privacy-gate), Python + PowerShell, pytest suite, CI, privacy gate.
