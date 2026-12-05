# 汲湍 v0.21.0 更新说明

本次更新是汲湍网络底层的“双引擎”架构升级：我们为 HTTP 下载引入了极其硬核的轻量级替代方案。

## 双引擎架构
- **标准 HTTP 引擎 (默认)**：继续使用基于 `reqwest` 的完整网络栈，稳定可靠，完美兼容各种复杂的 CDN、防盗链、重定向以及特殊的 TLS 配置。
- **极简 HTTP 引擎 (实验性)**：全新引入 `jituan-http-lite`。我们抛弃了庞大的第三方网络库，完全使用 `tokio` 和 `rustls` 手搓了底层的 HTTP/1.1 网络栈。体积从 2.69 MB 缩减至 **1.99 MB**，为追求极致轻量的极客提供了新的选择。
- **安全隔离与警告**：在安装向导中，极简引擎被标记为“实验性”。勾选时会有弹窗警告，说明其可能无法应对所有复杂的网络环境，推荐普通用户使用标准引擎。

## 体积状态
- `jituan.exe` (主程序)：**0.61 MB**
- `jituan-http.exe` (标准 HTTP 引擎)：**2.69 MB**
- `jituan-http-lite.exe` (极简 HTTP 引擎)：**1.99 MB**
- `jituan-gui.exe` (GUI)：5.09 MB
- `jituan-cli.exe` (CLI)：0.64 MB
- `jituan-p2p.exe` (P2P)：4.58 MB
- `jituan-ftp.exe` (FTP)：1.82 MB
- `jituan-hash.exe` (Hash)：0.54 MB

## 下一步计划
- 完善多任务队列调度。