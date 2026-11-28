# 汲湍 v0.19.1 更新说明

本次更新是一次底层的极限瘦身与架构收尾。在 v0.19.0 彻底打通跨平台底层后，我们重新启用了 Rust 的极限编译优化，并对 CLI 进行了深度的解耦。

## 架构颠覆：CLI 纯 IPC 化
- **物理级进度读取**：`jituan-cli.exe` 不再内置庞大的下载引擎，而是变成了纯 IPC 发令枪。它通过直接轮询目标目录下的 `.jtdl` 文件来计算进度，彻底剥离了 `tokio` 和 `reqwest` 依赖。
- **体积暴跌**：CLI 的体积从原本的 4.75 MB 暴降至 **0.59 MB**，成为极其罕见的、支持全协议的极简命令行客户端。

## 极限压缩优化
- 恢复了 `strip = true` 与 `panic = "abort"` 编译配置，移除了所有冗余的调试符号和错误堆栈展开代码，让每个插件都瘦骨嶙峋。

## 最终体积状态
- `jituan.exe` (主程序)：**2.70 MB**
- `jituan-gui.exe` (GUI)：**3.17 MB**
- `jituan-cli.exe` (CLI)：**0.59 MB** (史诗级瘦身)
- `jituan-p2p.exe` (P2P)：**4.59 MB**
- `jituan-ftp.exe` (FTP)：**1.81 MB**
- `jituan-hash.exe` (Hash)：**0.54 MB**

## 下一步计划
- 准备 AtomGit Actions 跨平台流水线（Linux 版本）。