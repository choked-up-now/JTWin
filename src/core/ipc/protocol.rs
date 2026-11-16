use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u32 = 1;

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Command {
    Hello { protocol_version: u32 },
    StartDownload {
        task_id: String,
        url: String,
        dir: String,
        filename: String,
        use_mirror: bool,
    },
    // 【合并】不再区分 P2P 或 FTP，统一派发给插件
    StartPlugin {
        task_id: String,
        engine: String, // "p2p" 或 "ftp"
        url: String,
        dir: String,
    },
    RunPostAction { path: String },
    CheckUpdate { allow_alpha: bool },
    InstallUpdate { url: String },
    Shutdown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    HelloAck {
        protocol_version: u32,
        core_version: String,
    },
    Progress {
        task_id: String,
        progress: f32,
        status: String,
    },
    Done {
        task_id: String,
        path: String,
    },
    Failed {
        task_id: String,
        error: String,
    },
    UpdateCheckResult {
        available: Option<(String, String)>,
    },
    Restarting,
    ActionDone {
        ok: bool,
        message: String,
    },
    Fatal {
        error: String,
    },
}