<div align="center"><img src="./assets/logo.svg" alt="Pakkit logo" width="96" height="96"></div>

# Pakkit: One GUI for winget, Chocolatey, Scoop, Homebrew, apt, dnf, flatpak, pacman, zypper, apk and snap

<div align="center"><img alt="CI" src="https://github.com/vgerbot-app/pakkit/actions/workflows/ci.yml/badge.svg"> <img alt="License" src="https://img.shields.io/badge/license-MIT-blue.svg"> <img alt="Version" src="https://img.shields.io/badge/version-0.1.0--rc.1-green.svg"> <img alt="Rust" src="https://img.shields.io/badge/rust-1.92%2B-orange.svg"> <img alt="Platform" src="https://img.shields.io/badge/platform-Windows%20%7C%20Linux%20%7C%20macOS-0078D6.svg"></div>

<p align="center">
🇺🇸 <a href="./README.md">English</a> | 🇨🇳 <a href="./README.zh.md">简体中文</a>
</p>

**点一下就装好，命令看得见。**

将多个主流包管理器整合为统一的图形化操作体验。从 Winget、Chocolatey 到 Snap，安装、更新、卸载一气呵成——告别命令行与多工具切换。使用 Rust + [gpui-kit](https://crates.io/crates/gpui-kit) 0.8 构建 —— 原生窗口，无 Electron / WebView。

所有操作都是对后端命令行的一层透明封装：界面上显示的命令行就是实际执行的命令行，不隐藏、不改写。

![预览](./assets/preview.png)

## 目录

- [特性](#特性)
- [安装](#安装)
- [使用](#使用)
- [多语言](#多语言)
- [项目结构](#项目结构)
- [贡献](#贡献)
- [许可证](#许可证)

## 特性

- **八个视图**：发现、分类、全部包、已安装、更新、源管理、设置、开源软件
- **开源软件**：远程 schema 2 目录仅收录具有当前 OSI 批准 SPDX 许可证的软件，并为每个条目展示源码仓库与许可证原文链接。保留官方脚本、安装器与便携版下载的明确确认；可选的 GitHub Releases 条目按需解析匹配当前平台的稳定版资产。完成状态明确区分已下载、已打开终端、已启动安装器与已检测安装。
- **队列抽屉**：安装 / 升级串行执行，并发可调（1–3），逐项显示命令行与进度
- **软件包详情**：后台调用后端自身的详情命令（`winget show`、`choco info`、`scoop info`、`apt show`、`dnf info`、`pacman -Si`、`zypper info`、`apk info`、`snap info`、`brew info`……）抓取并缓存，展示多行描述、发布说明、标签、发布者、许可、主页、安装类型、发布日期等
- **软件包图标**：自动抓取 favicon 并持久化缓存到磁盘
- **源管理**：添加 / 编辑 / 删除 / 重置 / 更新源，支持源导出
- **清单导入导出**：基于 `winget export` / `winget import`（winget 后端）
- **主题**：深色 / 浅色 / 跟随系统三档，5 个强调色
- **多语言界面**：五种语言即时切换并持久化，首次启动按操作系统语言自动选择
- **友好的错误信息**：后端退出码映射为可读说明（winget 为完整退出码表，其余后端覆盖 pkexec/polkit 拒绝等情形），良性退出码按成功处理

## 安装

### 系统要求

| 平台 | 要求 |
| --- | --- |
| Windows | Windows 10 1809 或更高版本，或 Windows 11；x86_64 或 ARM64。不支持 Windows 7、8 和 8.1。 |
| Linux | 64 位桌面系统，使用 X11 或 Wayland。预构建包基于 Ubuntu 24.04，需要兼容的 glibc 发行版；其他发行版请从源码构建。 |
| macOS | Intel 或 Apple Silicon 设备，macOS 10.15 Catalina 或更高版本。目前不提供 macOS 预构建版本，需从源码构建。 |

Pakkit 无法在 Windows 7 上运行：gpui 的 Windows 后端依赖较新的图形 API，而 Rust 的标准 MSVC 目标也要求 Windows 10 或更高版本。

### 下载预构建版本

从 [GitHub Releases](https://github.com/vgerbot-app/pakkit/releases) 下载最新构建：

| 平台 | 架构 | 产物 |
| --- | --- | --- |
| Windows | x86_64 | `.zip`（便携版）、`.msi`（安装包） |
| Windows | arm64 | `.zip`（便携版；暂无 MSI——cargo-wix 尚不能生成 arm64 安装包） |
| Linux | x86_64 / arm64 | `.deb`、`.rpm`、`.AppImage` |

每个版本同时附带 `pakkit-<版本>-checksums.txt`，可用 `sha256sum -c` 校验下载文件。

Linux 包会把二进制安装到 `/usr/bin/pakkit`，并附带桌面入口与图标。Windows 下解压 zip 直接运行 `pakkit.exe` 即可，也可使用 MSI 安装包（可选将 pakkit 加入 `PATH`）。

### 从源码构建

要求：Rust 1.92+（见 `rust-toolchain.toml`），Windows、Linux（X11/Wayland）或 macOS。

```bash
git clone https://github.com/vgerbot-app/pakkit.git
cd pakkit
cargo build --release
```

> [!NOTE]
> Windows 下运行需要系统已安装 [winget](https://learn.microsoft.com/windows/package-manager/winget/)（Windows 10 1809+ / Windows 11 通常已内置）、[Chocolatey](https://chocolatey.org/) v2 或 [Scoop](https://scoop.sh/)。Linux 下自动驱动检测到的本机后端：apt、dnf、flatpak、pacman（含 yay/AUR）、zypper、apk、snap 与 [Homebrew](https://brew.sh/)。macOS 下驱动 Homebrew。

## 使用

```bash
cargo run --release
```

或直接运行 `target/release/pakkit.exe`。

- 在「发现」/「全部包」中搜索软件包，点击安装后任务进入队列抽屉串行执行
- 在「更新」视图中升级单个或全部软件包
- 在「源管理」中添加私有源（需要管理员权限）
- 在「设置 → 外观」中切换主题、强调色与语言，设置持久化到 `settings.json`
- 打开「开源软件」搜索远程目录，按分类、操作系统或架构筛选。Pakkit 下载 `catalog/index.json` 及索引中的全部分类文件，组合后完整校验目录才显示条目。每个软件必须提供 `sourceRepository`、`license`、`licenseUrl`；字段缺失、SPDX 非法或弃用、`LicenseRef`、非 OSI 许可证都会拒绝整份目录。schema 1 目录不再兼容。加载失败可重试，不使用过期缓存、部分分类或内置条目。

### 动态 GitHub Releases

`official_page` 方法可以添加可选的 `release` 配置。`github_release` 来源声明 `repository` 和 `packages`；每个包声明受支持的 `format`、按架构区分的 `assets` 完整文件名匹配模式（仅支持 `*` 通配符），Windows 包还必须声明 `expectedSigner`。未配置 `release` 的条目继续打开官网，旧客户端会忽略此字段；遇到未来未知的 provider 时，新客户端也保留官网回退，因此现有目录保持兼容。

- **按需解析**：点击安装时才调用 GitHub 文档化的 `releases/latest` API，加载目录时不解析 release。只接受非草稿、非预发布的稳定版本。
- **严格选择**：根据宿主 OS、x86_64/ARM64 架构和 Linux 包管理器选择包格式与唯一一个已上传资产。DEB 要求 apt，RPM 要求 dnf 或 zypper。完整文件名零个或多个匹配、资产 URL 不属于所选仓库和版本，或缺少有效 SHA-256 digest，都会中止动态安装。
- **确认快照**：确认时固定一份包含版本、文件名、URL、大小、SHA-256 和安装动作的不可变快照。确认后的下载与执行只使用该快照，不再次查询 release 或重新选择资产。
- **完整性与传输**：下载文件的字节大小和 SHA-256 必须同时匹配，才会执行安装器、调用包管理器或打开文件。API、资产 URL 和每个重定向目标均须通过 HTTPS 校验。只有显式启用的本机开发/测试服务器允许 HTTP，远程 HTTP 一律拒绝。

| 解析格式 | 校验后的行为 |
| --- | --- |
| DEB / RPM | 通过现有 apt/dnf/zypper 后端安装，沿用 PackageKit/polkit 与可等待的 pkexec 授权路径。 |
| Windows EXE | 要求 Authenticode 有效、`expectedSigner` 主体精确匹配且 PE 架构匹配，然后通过 Windows shell 启动。Pakkit 只报告安装器已启动；UAC 提权由 Windows 处理。 |
| Windows MSI | 要求相同的 Authenticode/签名者检查及匹配的 MSI 架构，然后等待 `msiexec /i` 完成。Pakkit 区分安装完成、需要重启、取消和失败。 |
| macOS PKG / DMG | 仅通过 macOS `open` 打开已校验文件；Pakkit 不等待也不确认安装完成。 |
| Linux AppImage | 为已校验下载添加可执行权限并报告便携版已下载；不会自动运行。 |

Release provider 通过 provider 中立的 `ReleaseResolver` 扩展点接入，产出同一种受限快照，供确认、队列、下载和平台处理路径复用。动态 release 不做通用 HTML 抓取，也不提供任意命令执行；release 元数据和说明不会变成 shell 命令。

**当前限制：**

- 目前仅实现 GitHub release provider。
- SHA-256 digest 与资产元数据来自同一 GitHub 官方来源，不是独立签名或第二来源校验。Windows Authenticode 是额外的平台签名检查。
- 仍需在真实 Windows、macOS 和受支持的 Linux 系统上进行端到端验证。单元测试不能替代平台签名、提权和安装器行为的真机验证。

## 多语言

| 语言 | 代码 | 状态 |
| --- | --- | --- |
| 简体中文 | `zh-CN` | ✅ 基础语言 |
| 繁體中文 | `zh-TW` | ✅ |
| English | `en` | ✅ 回退语言 |
| 日本語 | `ja` | ✅ |
| 한국어 | `ko` | ✅ |

词条在编译期内置（rust-i18n），于 `locales/*.yml` 中维护。

## 项目结构

| 模块 | 职责 |
| --- | --- |
| `src/backends/` | 每个包管理器一个模块（winget、chocolatey、scoop、brew、apt、dnf、flatpak、pacman、zypper、apk、snap）：纯函数命令构造器、输出解析器、退出码映射（无 UI 依赖，可独立测试） |
| `src/model.rs` / `src/state.rs` | 数据模型与应用状态 |
| `src/queue.rs` | 安装 / 升级任务队列 |
| `src/shell.rs` | 主窗口视图 `AppView`，状态唯一变更入口 |
| `src/views.rs` / `src/widgets.rs` / `src/dialogs.rs` | 视图、组件与对话框（只读状态渲染） |
| `src/icons.rs` / `src/cache.rs` | favicon 抓取与磁盘缓存 |
| `src/theme.rs` / `themes/` | 主题与强调色 |
| `locales/` | 五种语言词条 |

更多细节见 [docs/architecture.md](./docs/architecture.md)。

## 贡献

欢迎 Issue 与 Pull Request。提交前请运行：

```bash
cargo fmt
cargo clippy
cargo test
```

## 许可证

[MIT](./LICENSE) © 2026 y1j2x34
