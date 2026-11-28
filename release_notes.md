# 汲湍 v0.19.2 更新说明

本次更新是汲湍迈向全平台的重要里程碑：我们正式发布了首个 Linux 原生版本，并对全局输出进行了纯文本化适配。

## 跨平台首发
- **首个 Linux 原生版本**：得益于 v0.18 系列底层的 LLVM/Clang 与 rustls 重构，汲湍现已完美支持在 Linux 原生运行。
- **极客终端适配**：彻底移除了所有终端输出、提示框和界面中的 Emoji 表情符号。在 Linux 纯字符终端下，彻底告别乱码和排版错位，回归纯净、高效的极客风格。
- **CLI 极致轻量**：Linux 版 `jituan-cli` 完美继承了微内核架构，剥离了所有 UI 依赖，仅凭 0.59 MB 的体积即可接管所有下载任务。

## 体积状态
- `jituan.exe` (Windows 主程序)：约 2.70 MB
- `jituan-gui.exe` (Windows GUI)：约 3.17 MB
- `jituan-cli` (跨平台 CLI)：约 0.59 MB
- `jituan-p2p` (跨平台 P2P)：约 4.59 MB

## 下一步计划
- 继续完善 Linux 桌面环境的 GUI 适配。