# 汲湍 v0.13.0 更新说明

本次更新把 v0.12.0 的“插件化”推进到底：**主程序退化为 Headless 调度核心，GUI 也变成插件**。这是跨平台战略的地基版本。

## 核心架构升级
- **Headless 主程序**：新增 `jituan.exe` 作为唯一入口，不链接 eframe、不链接 librqbit，编译产物只包含 HTTP 引擎与 IPC 服务端。
- **GUI 插件化**：图形界面独立为 `jituan-gui.exe`，通过本地 TCP 127.0.0.1 与主程序通信。UI 崩溃不影响后台下载任务，关闭窗口也不再中断进行中的下载。
- **进程级隔离全覆盖**：主程序、GUI 插件、P2P 插件现在是三个独立进程，任何一个崩溃都不会拖垮其余两个。

## 通信协议
- 主程序 ↔ GUI 插件：NDJSON over TCP，带协议版本握手，版本不匹配时明确报错而不是静默失败。
- 主程序 ↔ P2P 插件：协议升级为 `{event, task_id, progress, status}`，支持多任务并行下载。
- P2P 插件新增 `--task-id` 参数，主程序可同时管理多个 P2P 任务。

## 功能补强
- **GUI 断点续传**：HTTP 下载按秒持久化 `.jtdl` 进度文件，中断后重新发起同一任务即可从断点恢复。与 CLI 行为完全对齐。
- **更新安装更稳定**：主程序发起更新时，先通知 GUI 插件自行退出，再拉起安装器，避免 Inno Setup 因文件被占用而失败。
- **CLI P2P 能力随构建决定**：官方发布包中的 `jituan-cli.exe` 已编译 P2P 能力，`--features cli,p2p` 构建可复现。

## 轻量化
- `rfd`（文件对话框）与 `opener`（打开文件夹）从必选依赖下沉到 `gui` feature，主程序不再需要任何 GUI 系统库。
- 在 Linux 上构建主程序不再需要 X11 / Wayland / GTK，这是后续跨平台打包的前提。

## 升级提示
- 安装包内现在包含四个可执行文件：`jituan.exe`（主程序）、`jituan-gui.exe`（GUI 插件）、`jituan-cli.exe`（CLI）、`jituan-p2p.exe`（P2P 插件）。
- 桌面快捷方式和启动项已改为指向 `jituan.exe`。旧版本创建的快捷方式仍指向 `jituan-gui.exe`，升级后建议删除重建。
- 如果双击 `jituan.exe` 后无反应，请查看 `%APPDATA%\JiTuan\core.log`。