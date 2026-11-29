# 汲湍 v0.20.2 更新说明

本次更新是“架构精加工”系列的第二步：全面拥抱 Win32 原生 API。

## 系统底层深度原生化
- **彻底告别 CMD 弹窗**：打开文件夹和文件不再依赖 `cmd /C start`，改用纯正的 Windows 原生 `ShellExecuteW` API，彻底杜绝潜在的黑框闪现，速度毫秒级响应。
- **精准获取系统目录**：配置目录和默认下载目录不再依靠粗暴的读取环境变量，而是通过 `SHGetKnownFolderPath` 直接向系统请求真实的 Known Folders。即使你修改了系统“下载”文件夹的路径，汲湍也能精准识别。
- **保持极致轻量**：微软官方 `windows` 库仅在 Windows 平台编译，Linux/macOS 构建依然纯正无污染。得益于极限的 LTO 优化，主程序体积依然稳如泰山。

## 体积状态
- `jituan.exe` (主程序)：**0.61 MB**
- `jituan-gui.exe` (GUI)：约 5.09 MB
- `jituan-http.exe` (HTTP 引擎)：2.69 MB
- `jituan-cli.exe` (CLI)：0.64 MB
- `jituan-p2p.exe` (P2P)：4.58 MB
- `jituan-ftp.exe` (FTP)：1.81 MB
- `jituan-hash.exe` (Hash)：0.54 MB

## 下一步计划
- 继续探索底层 API（如防止系统休眠、磁盘空间预检），打磨下载器的极致体验。