# 汲湍 v0.14.0 更新说明

本次更新标志着汲湍从“单体多进程”正式迈向了“微内核 + 插件化”架构。同时，为了进一步榨干性能，我们进行了深度的编译级瘦身，并正式切换了开源协议。

## 架构重构：彻底合并同类项
- 泛化插件引擎：主程序不再硬编码任何关于 P2P 或未来 FTP 的逻辑。无论是拉起 `jituan-p2p.exe` 还是未来的 `jituan-ftp.exe`，全部统一收敛到一套 `start_plugin` 模块。
- 统一协议路由：移除了旧的协议硬编码判断，由新引入的 `determine_engine` 函数统一识别链接类型（如 magnet、ftp、http），并自动分发给对应的子进程。

## 极限瘦身报告
得益于 Rust 编译器的极限调优（开启 `lto = "fat"`、`opt-level = "z"`、`strip = true` 和 `panic = "abort"`），我们在不减损任何功能的前提下，实现了全平台产物体积的大幅缩减：
- `jituan.exe` (主程序)：4.23 MB -> **2.16 MB**
- `jituan-gui.exe` (GUI)：4.51 MB -> **2.99 MB**
- `jituan-p2p.exe` (P2P)：9.94 MB -> **4.66 MB**
- `jituan-cli.exe` (CLI)：10.41 MB -> **4.84 MB**

## 协议变更：拥抱 AGPL-3.0
- 从本版本起，汲湍的授权协议从 Apache-2.0 正式切换为 GNU Affero General Public License v3.0 (AGPL-3.0)。
- 这意味着任何人都可以学习、修改代码，但严禁闭源分发或白嫖商用。如果你的修改要对外发布，或者部署为网络服务，你必须公开全部源代码。

## 下一步计划 (Iteration 2)
- 在下一个迭代版本中，我们将继续裁剪依赖（如 `tokio` 和 `reqwest` 的 feature），并引入全新的 `jituan-ftp.exe` 插件，原生支持 FTP/FTPS 协议。