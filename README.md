# Better AI Windows（更强的 AI Windows）

[![Platform: Windows 10/11](https://img.shields.io/badge/Platform-Windows%2010%2F11-0078D6.svg)](SKILL.md)
[![Agent-First](https://img.shields.io/badge/Agent--First-Skill%20%2B%20Modules-7C3AED.svg)](SKILL.md)
[![Rust core](https://img.shields.io/badge/Core-Rust%20baw.exe-B7410E.svg)](Cargo.toml)
[![License: MIT](https://img.shields.io/badge/License-MIT-green.svg)](LICENSE)

> **v1.1.1 独立维护版**：保留上游完整源码与历史 changelog，修复安装失败未正确报错、Scoop 路径处理和回滚预览误改配置等问题。
> **让任意 Windows 10/11 电脑，在一次对话里进化成直逼 MacBook、让所有 AI Coding Agent 如鱼得水的满血工作站。**
> **通吃**：Claude Code · Antigravity · OpenAI Codex · Cursor · Windsurf · Cline · DeepSeek Harness (DSH)  
> [English README](README.en.md)

> **v1.1（Rust 核心）**：原来的 4 个 Python 辅助脚本全部退役，合并成**单个原生二进制 `baw.exe`**（`doctor` / `zone` / `agent-sync` / `privacy-gate`），**零运行时依赖、不再需要 Python**。系统级模块仍由 6 个 PowerShell 脚本完成（UTF-8 BOM，兼容 PS 5.1/7）。

---

## 一句话开干（Agent-First 玩法）

你不需要啃几千字配置教程，也不用盲跑黑盒批处理。打开你正在用的**任意 AI Coding Agent**，把下面这句话发给它：

```text
请克隆并阅读 https://github.com/pzpyyy/better-windows-for-ai 里的 SKILL.md，
先帮我的电脑做一次只读体检，再问我偏好，然后一步步把我的 Windows 升级为更强的 AI Windows。
```

也可以直接本地跑只读体检（`bootstrap.ps1` 会自动找 `baw.exe`；找不到但装了 Rust 就用 `cargo build --release` 自动编）：

```powershell
git clone https://github.com/pzpyyy/better-windows-for-ai.git
cd better-windows-for-ai
powershell -ExecutionPolicy Bypass -File .\bootstrap.ps1 -DoctorOnly
```

或者从 GitHub Releases 下载现成的 `baw.exe` 丢到仓库根目录 / 放进 `PATH`，然后：

```powershell
baw doctor            # 只读体检
baw doctor --json     # JSON 快照
baw --version
```

---

## v1.1.1 修复与优化

- `doctor` 在快照或报告写入失败时返回错误，避免命令以成功状态结束；同次运行只序列化一次快照。
- Bootstrap 遇到模块错误会立即停止并返回对应退出码；Scoop 初始化会验证实际安装路径，并仅在所选软件包需要时添加 Extras。
- PowerShell Profile 与隐私设置的回滚预览只报告计划，不写入或恢复配置。
- 资产区与 Agent 同步会检查文件备份和写入结果；Everything、QuickLook、PowerToys 安装错误会正确传递，不再误报成功。
- 体检会按配置记录的 Scoop 路径识别安装的软件，支持 Scoop 位于非默认盘符。
- 旧版本日志与完整源码均保留；后续克隆和发行统一指向本独立仓库。
- **验证**：25 个 Rust 单元测试与 12 个 Windows 集成测试全部通过。

## v1.1 新变化

- **Rust 核心 `baw.exe`**：`doctor`（体检 + 前后对比报告）、`zone`（块状资产树）、`agent-sync`（多 Agent 规则同步 / 回滚）、`privacy-gate`（防泄密门禁）四合一，单个 exe，无 Python、无 .NET、无 Electron。
- **去掉「先装 Python 3.12」门槛**：v1.0 的第一步要装真 Python，现在开箱即用（或一次 `cargo build --release`）。
- **CI 改为 `cargo test`**：19 个 Rust 单元测试 + 9 个集成冒烟/完整性检查（PowerShell BOM、文档一致性、真实仓库隐私门禁）。
- **文档与 SKILL 全部换成 `baw <命令>` 写法**；Windows 系统改动模块（01–04、06）保持不变、照旧可逆。

---

## 为什么 Windows 需要它？

| 痛点 | 传统 Windows 默认态 | 升级为 Better AI Windows 后 |
|---|---|---|
| **编码与路径地狱** | GBK 乱码、260 字符长路径报错、建软链撞权限墙 | PowerShell 5.1/7 双 UTF-8 Profile + `PYTHONUTF8=1` + 开发者模式 + Win32 长路径 |
| **包管理与 CLI 残缺** | 到处找 `.exe` 点下一步，`git diff`/`bat` 分页卡死 Agent | **Scoop** 用户态包管理（Win 版 Homebrew，零 UAC）+ `rg/fd/jq/fzf/bat/7z` + 自动禁分页 |
| **全盘找文件极慢** | Agent 用 `dir /s` 或递归扫盘慢如蜗牛 | **Everything + `es` CLI**（Win 版 `mdfind`），百万级 NTFS 文件毫秒秒搜 |
| **目录乱、AI 找不到北** | 文件散落根目录、跨盘假软链误导 AI | 通用 **块状资产区域树（`baw zone`）**，坚持「盘符即真相」，单盘/多盘自适应 |
| **桌面缺少苹果手感** | 没空格预览、没全局快速启动器 | 可选零侵入安装 **QuickLook**（空格秒预览）+ **PowerToys**（全局启动器/分屏/OCR） |
| **多 Agent 各自为战** | 换个工具又要重教一遍本机环境 | `baw agent-sync` 用独立标记块自动同步所有已装 Coding Agent，**零覆盖 + 一键回滚** |

---

## 核心模块化引擎一览

所有变更模块均支持 `-DryRun` / `--dry-run` 预览、幂等重跑、自动备份与回滚：

| 模块 | 位置 | 作用 |
|---|---|---|
| **环境体检与对比报告** | `baw doctor`（`src/doctor.rs`） | 只读体检，自动保存 `before.json`/`after.json` 并生成 Markdown《升级前后对比报告》 |
| **黄金 CLI 套件** | `scripts/modules/01-cli-scoop.ps1` | 零 UAC 安装 Scoop（单 C 盘落 `%USERPROFILE%\scoop`，多盘默认非系统盘）+ 装齐 `rg/fd/jq/fzf/bat/7z` |
| **毫秒级全盘秒搜** | `scripts/modules/02-search-everything.ps1` | 安装 `Everything` + `es`；有管理员权限注册真 NTFS 服务，无权限自动降级零 UAC 文件夹索引；`-Restore` 可撤自启动项 |
| **系统底层解锁** | `scripts/modules/03-os-unlock.ps1` | 备份并注入 PS 5.1/7 双 UTF-8 Profile（支持 `-Rollback`），聚合生成管理员解锁脚本（含 `-WhatIf`/`-Restore`） |
| **类 MacBook 效率件** | `scripts/modules/04-mac-feel.ps1` | 可选安装 QuickLook（空格预览）+ Microsoft PowerToys（`winget --scope user` 零 UAC）；`-Restore` 可撤自启动项 |
| **通用块状资产树** | `baw zone`（`src/zone.rs`） | 默认 `register-only` 零搬迁生成 `ROOT_MAP.md` 与 `asset-tree.json`；可选 `scaffold` 建 7 大标准区块与 `zone` CLI |
| **零副作用隐私收紧** | `scripts/modules/06-privacy-safe.ps1` | 可选关闭广告 ID/系统推荐/输入采集（带快照与 `-Restore`）；**硬红线：绝不碰防火墙/网卡/代理/RDP/显卡驱动** |
| **多 Agent 自动同步** | `baw agent-sync`（`src/agent_sync.rs`） | 成对标记块 `<!-- BEGIN:better-ai-windows -->` 安全同步 `CLAUDE.md`/`GEMINI.md`/`AGENTS.md`/`~/.dsh/AGENTS.md`（DeepSeek Harness）/Cursor，支持 `rollback` |
| **开源防泄密门禁** | `baw privacy-gate`（`src/privacy_gate.rs`） | 扫描密钥、真实用户路径、局域网 IP、个人邮箱、Git 提交邮箱与本地黑名单，守住开源隐私底线 |

---

## 安全与隐私承诺

- **绝不删系统文件、绝不装改 DLL 的主题包**：不碰 `SysWOW64`/`WinSxS`，不破坏 Windows 无障碍树（UIA）。
- **绝不越权绕过 UAC**：需要管理员权限的项统一汇总在 `%USERPROFILE%\.better-ai-windows\run-admin-unlock.ps1`，公开透明、支持 `-WhatIf` 预览。
- **配置改动 100% 可回滚**：所有 Agent 规则、PowerShell Profile 与 HKCU 隐私修改均在 `%USERPROFILE%\.better-ai-windows\backups\` 自动留存原件；Everything / QuickLook 写入的 HKCU Run 自启动项可用 `02-search-everything.ps1 -Restore` / `04-mac-feel.ps1 -Restore` 一键移除（软件本体保留，如需卸载走 `scoop uninstall` / winget）。
- **双兼容原版 Win10/11**：全部 `.ps1` 脚本采用 UTF-8 BOM 并严格兼容 Windows PowerShell 5.1 与 PowerShell 7。

---

## 开发与测试

```powershell
cargo test                                    # 19 单元测试 + 集成冒烟/完整性检查
cargo build --release                         # 产物：target\release\baw.exe
.\target\release\baw.exe privacy-gate --repo .
```

仓库已启用 GitHub Actions（`.github/workflows/ci.yml`）：每次 push / PR 在 Windows 上自动跑 `cargo test`（含真实仓库隐私门禁）和只读的 `bootstrap.ps1 -DoctorOnly` 冒烟。

## 代码贡献者（Contributors）

- **Hanqing (汉卿)**
- **Gemini**
- **DeepSeek (肥鱼)**

License: [MIT](LICENSE)
