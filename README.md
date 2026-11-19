# 汲湍 (JiTuan)

[![Version](https://img.shields.io/badge/version-0.16.0-blue.svg)](https://atomgit.com/choked-up-now/JTWin/releases)
[![License](https://img.shields.io/badge/license-AGPL--3.0-green.svg)](LICENSE)
[![Platform](https://img.shields.io/badge/platform-Windows-lightgrey.svg)]()
[![Language](https://img.shields.io/badge/language-Rust-orange.svg)](https://www.rust-lang.org/)
[![Architecture](https://img.shields.io/badge/architecture-Microkernel%20%2B%20Plugins-brightgreen.svg)]()

极致轻量、多线程并发的现代化下载引擎。基于 Rust 编写，采用“微内核 + 进程级插件”架构：主程序只做任务调度与 IPC 通信，所有网络协议（GUI、P2P、FTP 等）全部下沉为独立插件进程。

## 核心特性

- **极限微内核**：`jituan.exe` 剥离了一切非必要依赖，移除了正则引擎、跨平台路径探测等第三方库，直接调用系统原生 API。主程序体积被极限压缩至仅 **1.06 MB**（无任何外部运行时）。
- **多协议插件化**：P2P、FTP、甚至图形界面（GUI）统统作为独立进程运行。主程序只负责拉起它们，并通过标准输入输出（stdout）和本地 TCP 解析 JSON 协议。
- **绝对的崩溃隔离**：任何插件（如磁力链解析导致的内存溢出、或 GUI 渲染卡死）发生崩溃，都不会影响主程序在后台默默下载。
- **后台驻留**：关掉 GUI 窗口不会中断下载，主程序会在后台继续工作，并在无 GUI 连接 30 秒后自动安全退出。
- **智能线程动态调节 (AIMD)**：基于微块任务队列，带宽充足时自动增加线程，触发风控/限速时立刻线程减半。
- **断点续传**：HTTP 下载按秒持久化 `.jtdl` 进度文件，FTP 原生支持 REST 续传，任意时刻中断均可无缝恢复。
- **按需定制安装**：采用 NSIS 打包，安装向导支持中英双语，可自由勾选所需插件，体积极致轻量。

## 安装指南

请前往 [Releases](https://atomgit.com/choked-up-now/JTWin/releases) 页面下载最新的安装包（`JiTuan_vX.Y.Z_Setup.exe`）。

安装向导中提供以下可选组件：
- **核心 (Core)**：必选。汲湍的调度引擎。
- **图形界面 (GUI Plugin)**：可选。提供用户交互。
- **P2P 插件**：可选。用于下载磁力链接或种子文件。
- **FTP 插件**：可选。用于下载标准 FTP 或 FTPS 资源。
- **命令行版 (CLI)**：可选。自动加入系统环境变量 `PATH`。

## 从源码构建

本项目使用标准的 Rust 工具链，确保已安装 Rust 环境以及 NSIS 打包工具。

```bash
# 1. 编译微内核主程序（零 feature，开启了极限体积优化）
cargo build --release --bin jituan

# 2. 编译 GUI 插件
cargo build --release --features gui --bin jituan-gui

# 3. 编译 CLI 前端
cargo build --release --features cli --bin jituan-cli

# 4. 编译 P2P 插件
cargo build --release --features p2p --bin jituan-p2p

# 5. 编译 FTP 插件
cargo build --release --features ftp --bin jituan-ftp
```

## 开源协议
本项目采用 [GNU Affero General Public License v3.0 (AGPL-3.0)](LICENSE) 开源协议。
这意味着你可以自由修改和分发代码，但如果将其部署为网络服务，或者修改后分发，必须开源你修改后的全部代码，以此杜绝任何未经授权的闭源“换皮”与商业白嫖。