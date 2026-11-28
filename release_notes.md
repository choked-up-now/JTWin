# 汲湍 v0.20.0 更新说明

从 v0.20.0 开始，汲湍进入全新的“架构精加工”系列更新。本系列不再增加新功能，而是专注于消除底层技术债、合并重复逻辑、以及进一步打磨代码的极客纯度。

## 架构精加工 (Step 1)
- **抽离 IPC 客户端**：将原本分散在 GUI 和 CLI 代码中极度冗余的“寻找端口、拉起主程序、握手通信”逻辑，全部重构至核心库的 `IpcClient` 中。
- **彻底消除重复**：GUI 与 CLI 的连接代码被极度精简，不仅维护成本降低，IPC 协议握手流程也获得了统一的错误处理。

## 体积状态
- `jituan.exe` (主程序)：2.70 MB
- `jituan-gui.exe` (GUI)：3.17 MB
- `jituan-cli.exe` (CLI)：0.64 MB
- `jituan-p2p.exe` (P2P)：4.59 MB
- `jituan-ftp.exe` (FTP)：1.81 MB
- `jituan-hash.exe` (Hash)：0.54 MB

## 下一步计划 (Step 2)
- 开始将 `engine.rs` 与 `storage.rs` 的下载引擎核心抽离，为打造独立的 `jituan-http.exe` 插件做准备。