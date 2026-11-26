# 汲湍 v0.18.0 更新说明

本次更新是汲湍底层基建的里程碑，我们完成了从 MSVC 工具链向 LLVM/Clang 的全面迁移，并实现了纯静态链接，为未来的跨平台战略扫清了最后的障碍。

## 底层架构跨平台重构
- **拥抱 LLVM/Clang 工具链**：彻底抛弃庞大的 MSVC，采用纯正的开源工具链（gnullvm + Clang），编译速度大幅提升，不再受制于系统环境。
- **纯静态链接**：通过开启 `+crt-static`，所有产物不再依赖微软的 C 运行库（无需安装 VC++ Redist）。下载即用，绝无“找不到 xxx.dll”的报错。
- **替换为 rustls**：全面弃用依赖系统底层的 `native-tls`，改用纯 Rust 实现的 `rustls`。这不仅提升了安全性，更标志着我们随时可以直接通过 `cargo build` 编译出完美的 Linux 和 macOS 原生版本。
- **系统 API 原生隔离**：新增 `sys` 模块，通过 Rust 的 `#[cfg]` 条件编译（Tree Shaking），将 Windows 与 Linux 的底层调用（如路径获取、哈希计算、打开文件）完美物理隔离。

## 体积状态
虽然引入了纯静态的 C 运行库和 rustls，但得益于严苛的编译优化，产物体积依然维持在全网顶尖的极客级别：
- `jituan.exe` (主程序)：**1.45 MB**
- `jituan-gui.exe` (GUI)：**3.17 MB**
- `jituan-p2p.exe` (P2P)：**4.58 MB**
- `jituan-ftp.exe` (FTP)：**1.81 MB**
- `jituan-hash.exe` (Hash)：**0.54 MB**
- `jituan-cli.exe` (CLI)：**4.74 MB**

## 下一步计划
- 发布 Linux 跨平台原生二进制版本（已在技术栈上完全就绪）。