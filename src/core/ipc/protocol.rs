// Copyright (C) 2026 choked-up-now
// SPDX-License-Identifier: AGPL-3.0-only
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
        expected_hash: Option<String>,
    },
    StartPlugin {
        task_id: String,
        engine: String,
        url: String,
        dir: String,
        expected_hash: Option<String>,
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
        hash_status: Option<HashStatus>,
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum HashStatus {
    Verified { algorithm: String, hash: String },
    Mismatch { expected: String, actual: String },
    Unsupported { expected: String, error: String },
}