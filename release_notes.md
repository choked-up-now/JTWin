# 汲湍 v0.20.6 更新说明

本次更新是“架构精加工”系列的终章：正式完成了 macOS 原生打包布局，宣告全平台系统级支持的完整闭环。

## macOS 原生应用支持
- **标准 App Bundle 支持**：新增了 `Info.plist` 模板和 `build_mac.sh` 构建脚本。在 macOS 环境下，开发者只需运行该脚本，即可生成标准的 `JiTuan.app` 应用包。
- **完美隐藏终端**：通过底层配置，macOS 上的 GUI 插件将作为独立的原生窗口运行，核心与插件完全在后台静默调度，不再有黑色终端窗口的干扰。
- **生成 DMG 安装镜像**：构建脚本内置了对 `create-dmg` 的调用。如果 Mac 开发环境装有该工具，可以直接一键打出漂亮的 `.dmg` 安装包。
- **GitHub Actions 全自动流水线**：引入了云端编译配置。只需在 GitHub 上推送版本 Tag，GitHub Actions 就会自动在 Mac 虚拟机中完成编译、组装 `.app`、生成 `.dmg`，并直接发布到 Release 页面。

## 最终体积状态
至此，汲湍在三大平台均保持极致轻量：
- `jituan.exe` (Windows 主程序)：**0.61 MB**
- `jituan` (Linux/macOS 主程序)：约 **0.61 MB**
- `jituan-gui` (GUI 插件)：约 5.09 MB
- `jituan-http` (HTTP 引擎)：2.69 MB
- `jituan-cli` (CLI)：0.64 MB
- （P2P、FTP、Hash 插件均维持原有极小体积）

## 下一步计划
- 正式开启 v0.21.0 功能跃迁，引入多任务队列调度与全局限速引擎。