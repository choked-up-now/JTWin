# 汲湍 (JiTuan)

[![Version](https://img.shields.io/badge/version-0.13.0-blue.svg)](https://atomgit.com/choked-up-now/JTWin/releases)
[![License](https://img.shields.io/badge/license-Apache--2.0-green.svg)](LICENSE)
[![Platform](https://img.shields.io/badge/platform-Windows-lightgrey.svg)]()
[![Language](https://img.shields.io/badge/language-Rust-orange.svg)](https://www.rust-lang.org/)
[![Architecture](https://img.shields.io/badge/architecture-Headless%20Core%20%2B%20Plugins-brightgreen.svg)]()

极致轻量、多线程并发的现代化下载引擎。基于 Rust 编写，采用“Headless 核心 + 进程级插件”架构：核心只做调度与 HTTP 下载，GUI 与 P2P 都是可独立崩溃的插件进程。

## 核心特性

- **Headless 主程序**：`jituan.exe` 是纯调度核心，不链接 eframe、不链接 librqbit，只保留 HTTP 多线程引擎与 IPC 服务端。
- **GUI 插件化**：图形界面独立为 `jituan-gui.exe`，通过本地 TCP 与主程序通信。UI 崩溃或卡死不影响后台下载任务，关窗口也不会中断进行中的下载。
- **P2P 插件化**：P2P 引擎独立为 `jituan-p2p.exe`，主程序通过子进程与 stdout 读取进度。安装时按需勾选，崩溃隔离。
- **智能线程动态调节 (AIMD)**：基于微块任务队列，带宽充足时自动增加线程，触发风控/限速时立刻线程减半。
- **断点续传**：HTTP 下载按秒持久化 `.jtdl` 进度文件，任意时刻中断后重新发起同一任务即可续传。
- **满血 P2P 引擎**：插件底层全面接入成熟网络栈，原生支持 DHT 去中心化节点发现与 UDP 打洞。
- **自动化动作引擎 (Actions)**：下载完成后，可根据文件后缀名自动调用外部程序（如 7-Zip 静默解压）。
- **外挂式多语言支持**：启动自动跟随系统语言，语言包以 JSON 外挂形式存放于 AppData 目录。
- **字体自定义**：内置跨平台系统字体自适应，支持用户手动加载任意 `.ttf` 或 `.ttc` 字体。
- **按需定制安装**：安装向导可自由选择是否安装 P2P 插件或 CLI 命令行工具。

## 安装指南

请前往 [Releases](https://atomgit.com/choked-up-now/JTWin/releases) 页面下载最新的安装包（`JiTuan_vX.Y.Z_Setup.exe`）。

安装向导中提供以下可选组件：
- **核心与界面 (Main)**：必选。包含 `jituan.exe` 主程序与 `jituan-gui.exe` 图形界面。
- **P2P 插件 (P2P Plugin)**：可选。如需下载磁力链接或种子文件，请勾选。
- **命令行版 (CLI)**：可选。自动加入系统环境变量 `PATH`，适合脚本与极客用户。

## 使用指南

### GUI 桌面模式
双击 `jituan.exe`（或桌面快捷方式）。主程序会在后台启动 IPC 服务，并拉起 `jituan-gui.exe` 显示界面。支持粘贴链接自动提取文件名、自定义保存路径、镜像测速、断点续传。若需下载磁力链，请确保安装时勾选了 P2P 插件。

> 如果双击后无反应，请查看 `%APPDATA%\JiTuan\core.log` 获取主程序启动日志。

### 命令行模式 (CLI)
```bash
# 基础 HTTP 下载
jituan-cli https://example.com/file.zip

# 下载磁力链接（需要 CLI 编入 p2p feature，官方安装包中的 CLI 已包含）
jituan-cli "magnet:?xt=urn:btih:..."

# 下载完成后自动执行外部动作（如调用 7-Zip 解压）
jituan-cli https://example.com/file.zip --action
```

> CLI 是独立可执行文件，P2P 能力由构建时是否启用 `p2p` feature 决定，与是否安装 `jituan-p2p.exe` 插件无关。官方发布包中的 `jituan-cli.exe` 已编译 P2P 能力。

### 自动化规则 (actions.json)
首次运行会在 `C:\Users\你的用户名\AppData\Roaming\JiTuan\` 释放 `actions.json` 配置文件。你可以自由定义后缀与程序的映射：
```json
[
  {
    "ext": "zip",
    "action": "execute",
    "app_path": "C:\\Program Files\\7-Zip\\7z.exe",
    "args": ["x", "{file}", "-o{dir}", "-y"]
  }
]
```
*(占位符 `{file}` 代表下载的文件路径，`{dir}` 代表保存目录)*

## 从源码构建

本项目使用标准的 Rust 工具链，确保已安装 Rust 环境。

```bash
# 1. 编译 Headless 主程序（零 feature，产物最干净）
cargo build --release --bin jituan

# 2. 编译 GUI 插件
cargo build --release --features gui --bin jituan-gui

# 3. 编译 CLI 前端（含 P2P）
cargo build --release --features cli,p2p --bin jituan-cli

# 4. 编译 P2P 插件
cargo build --release --features p2p --bin jituan-p2p
```
编译产物为 `jituan.exe`、`jituan-gui.exe`、`jituan-cli.exe` 与 `jituan-p2p.exe`，需放在同一目录下才能互相拉起。

## 技术架构

- **主程序**：`jituan.exe`，Headless，只依赖 `tokio` / `reqwest` / `serde`，通过 TCP 127.0.0.1 提供 IPC 服务端。
- **GUI 插件**：`jituan-gui.exe`，`eframe` (egui) 原生渲染，作为 IPC 客户端连接主程序。
- **P2P 插件**：`jituan-p2p.exe`，`librqbit` 网络栈，通过 stdout 向主程序回传 JSON 进度。
- **调度层**：自研 `Semaphore` 令牌桶 + 4MB 微块任务队列，AIMD 动态线程调节。
- **进程通信**：主程序 ↔ GUI 走 NDJSON over TCP；主程序 ↔ P2P 插件走 NDJSON over stdout。
- **自动化**：配套 PowerShell CI/CD 流水线，一键完成编译、打包、Git 推送与 Release 发布。

## 开源协议

本项目采用 [Apache License 2.0](LICENSE) 开源协议。