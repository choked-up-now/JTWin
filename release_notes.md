# 汲湍 v0.20.1 更新说明

本次更新是“架构精加工”系列的重头戏：彻底完成了 HTTP 下载引擎的插件化独立。

## 架构巨变：主程序史诗级瘦身
- **剥离所有重型网络依赖**：主程序 (`jituan.exe`) 彻底移除了 `reqwest` 和 `rustls`，变成纯粹的调度微内核。
- **HTTP 引擎插件化**：全新的 `jituan-http.exe` 接管了原本主程序里所有的镜像测速、分片下载与断点续传（`.jtdl`）逻辑。
- **主程序体积暴跌**：剥离网络栈后，`jituan.exe` 的体积从原本的 **2.70 MB 直接暴跌至 0.61 MB**。
- **更新逻辑下放**：检查更新和下载安装包的工作被交给了 `jituan-gui.exe` 自行处理，主程序不再参与任何外部网络请求。

## 体积状态
- `jituan.exe` (主程序)：**0.61 MB**
- `jituan-gui.exe` (GUI)：**5.09 MB**
- `jituan-http.exe` (HTTP 引擎)：**2.69 MB**
- `jituan-cli.exe` (CLI)：**0.64 MB**
- `jituan-p2p.exe` (P2P)：**4.58 MB**
- `jituan-ftp.exe` (FTP)：**1.81 MB**
- `jituan-hash.exe` (Hash)：**0.54 MB**

## 下一步计划
- 继续缩减插件体积，合并重复的依赖库。