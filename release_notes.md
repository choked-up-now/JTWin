# 汲湍 v0.20.3 更新说明

本次更新是“架构精加工”系列的第三步：为下载体验加上系统级的“防护盾”。

## 系统级防护
- **防休眠机制**：调用原生 `SetThreadExecutionState` API，只要汲湍正在执行下载任务，就绝不允许 Windows 进入睡眠状态。下载一结束，立刻解除休眠限制。
- **磁盘空间预检**：引入 `GetDiskFreeSpaceExW`，在新建任务前智能检测目标文件夹所在磁盘的剩余空间。空间不足会直接报错并提示所需大小，再也不会出现“下到 99% 磁盘爆满崩溃”的惨剧。

## 体积状态
得益于精细的依赖裁剪与 Win32 原生调用，主程序的体积依然维持在骇人听闻的极小范围内。
- `jituan.exe` (主程序)：**0.61 MB**
- `jituan-gui.exe` (GUI)：5.09 MB
- `jituan-http.exe` (HTTP 引擎)：2.69 MB
- `jituan-cli.exe` (CLI)：0.64 MB
- `jituan-p2p.exe` (P2P)：4.58 MB
- `jituan-ftp.exe` (FTP)：1.81 MB
- `jituan-hash.exe` (Hash)：0.54 MB

## 下一步计划
- 在跨平台版本中补齐磁盘预检（Linux 的 statvfs）和防休眠机制。