
#### 2. `release_notes.md` 全文
```markdown
# 汲湍 v0.14.1 更新说明

本次更新是 Iteration 2 的第一阶段，我们向极致性能与体积迈出了坚实的一步。同时修复了底层依赖精简带来的兼容性问题。

## 依赖深度裁剪
- **Tokio 模块精简**：移除了原先的 `full` 特性，精确定位至 `rt-multi-thread`、`net`、`io-util`、`fs`、`time`、`macros`、`sync` 和 `process` 模块，剔除了无用的信号处理与底层调度代码。
- **Reqwest 瘦身**：去除了 `json` 和 `http2` 特性。自动更新模块（`updater.rs`）改为使用 `serde_json` 手动解析响应文本，从而避免了引入庞大的 HTTP/2 协议栈和 JSON 请求构建器。

## 极限瘦身新突破
在不断压榨编译器和依赖后，我们的主程序终于跌破 2MB 大关：
- `jituan.exe` (主程序)：2.16 MB -> **1.97 MB**
- `jituan-cli.exe` (CLI)：4.84 MB -> **4.66 MB**
- `jituan-p2p.exe` (P2P)：4.66 MB -> **4.48 MB**
- `jituan-gui.exe` (GUI)：**2.99 MB** (维持原体积，由于渲染引擎依赖无法进一步剥离)

## 下一步计划 (Iteration 2.2)
- 引入全新的 `jituan-ftp.exe` 插件，原生支持 FTP/FTPS 协议。