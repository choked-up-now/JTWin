# 汲湍 (JiTuan)

[![Version](https://img.shields.io/badge/version-0.12.0-blue.svg)](https://atomgit.com/choked-up-now/JTWin/releases)
[![License](https://img.shields.io/badge/license-Apache--2.0-green.svg)](LICENSE)
[![Platform](https://img.shields.io/badge/platform-Windows-lightgrey.svg)]()
[![Language](https://img.shields.io/badge/language-Rust-orange.svg)](https://www.rust-lang.org/)
[![Architecture](https://img.shields.io/badge/architecture-HTTP%20%2B%20P2P%20Plugin-brightgreen.svg)]()

极致轻量、多线程并发的现代化下载引擎。基于 Rust 编写，采用创新的“核心 + 插件”架构，兼顾极客的命令行效率与普通用户的图形界面体验。

## 核心特性

- **极致轻量 (主程序)**：主程序 `jituan-gui.exe` 彻底剥离了 P2P 依赖，体积大幅缩减，专注纯 HTTP 多线程分片下载与断点续传。
- **P2P 插件化**：P2P 引擎独立为 `jituan-p2p.exe` 插件。主程序通过子进程调用与标准输出流（stdout）实时解析进度。即插即用，崩溃隔离。
- **智能线程动态调节 (AIMD)**：基于微块任务队列，在带宽充足时自动增加线程，在触发风控/限速时立刻线程减半，完美平衡速度与封禁风险。
- **满血 P2P 引擎**：插件底层全面接入成熟网络栈，原生支持 DHT 去中心化节点发现与 UDP 打洞，公网磁力链下载速度实测突破 35 MB/s。
- **自动化动作引擎 (Actions)**：下载完成后，可根据文件后缀名自动调用外部程序（如 7-Zip 静默解压、调用指定播放器），真正实现“下载即用”。
- **外挂式多语言支持**：启动自动跟随系统语言，支持随时切换。语言包以 JSON 外挂形式存放于 AppData 目录。
- **字体自定义**：内置跨平台系统字体自适应，同时支持用户手动加载任意 `.ttf` 或 `.ttc` 字体。
- **按需定制安装**：安装向导提供组件选择，用户可自由决定是否安装 P2P 插件或 CLI 命令行工具。

## 安装指南

请前往 [Releases](https://atomgit.com/choked-up-now/JTWin/releases) 页面下载最新的安装包（`JiTuan_vX.Y.Z_Setup.exe`）。

安装向导中提供以下可选组件：
- **主程序 (Main)**：必选。提供纯 HTTP 的图形界面下载功能。
- **P2P 插件 (P2P Plugin)**：可选。如果需要下载磁力链接或种子文件，请务必勾选。
- **命令行版 (CLI)**：可选。自动加入系统环境变量 `PATH`，适合脚本与极客用户。

## 使用指南

### GUI 桌面模式
双击运行 `jituan-gui.exe`。支持粘贴链接自动提取文件名、自定义保存路径、镜像测速。若需下载磁力链，请确保同目录下存在 `jituan-p2p.exe`。

### 命令行模式 (CLI)
```bash
# 基础 HTTP 下载
jituan-cli https://example.com/file.zip

# 下载磁力链接（CLI 已内嵌 P2P 模块）
jituan-cli "magnet:?xt=urn:btih:..."

# 下载完成后自动执行外部动作（如调用 7-Zip 解压）
jituan-cli https://example.com/file.zip --action
```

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
# 1. 编译极轻量主程序 (纯 HTTP)
cargo build --release --features gui,cli

# 2. 编译 P2P 插件
cargo build --release --features p2p --bin jituan-p2p
```
编译产物将分别生成 `jituan-gui.exe`、`jituan-cli.exe` 和 `jituan-p2p.exe`。

## 技术架构

- **网络层**：`reqwest` + `tokio`（主程序），`librqbit`（P2P 插件）。
- **调度层**：自研 `Semaphore` 令牌桶，动态计算并发配额。
- **进程通信**：插件通过 JSON 字符串实时向主程序 stdout 打印下载进度。
- **界面层**：`eframe` (egui) 原生渲染。
- **自动化**：配套 PowerShell CI/CD 流水线，一键完成编译、打包、Git 推送与 Release 发布。

## 开源协议

本项目采用 [Apache License 2.0](LICENSE) 开源协议。