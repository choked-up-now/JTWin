// Copyright (C) 2026 choked-up-now
// SPDX-License-Identifier: AGPL-3.0-only

use clap::Parser;
use std::io::Write;

#[derive(Parser, Debug, Clone)]
#[command(name = "jituan-plugin")]
pub struct PluginArgs {
    #[arg(short, long)]
    pub url: String,
    #[arg(short, long)]
    pub dir: String,
    #[arg(long)]
    pub task_id: String,
    /// HTTP 插件专属：文件名
    #[arg(long)]
    pub filename: Option<String>,
    /// HTTP 插件专属：是否使用镜像
    #[arg(long, default_value_t = false)]
    pub use_mirror: bool,
}

#[derive(Clone)] // 【新增】允许克隆
pub struct PluginReporter {
    task_id: String,
}

impl PluginReporter {
    pub fn new(task_id: String) -> Self {
        Self { task_id }
    }

    pub fn progress(&self, progress: f32, status: &str) {
        let json = serde_json::json!({
            "event": "progress",
            "task_id": &self.task_id,
            "progress": progress,
            "status": status,
        });
        println!("{}", json);
        let _ = std::io::stdout().flush();
    }

    pub fn done(&self, path: &str) {
        let json = serde_json::json!({
            "event": "done", "task_id": &self.task_id, "path": path,
        });
        println!("{}", json);
        let _ = std::io::stdout().flush();
    }

    pub fn error(&self, error: &str) {
        let json = serde_json::json!({
            "event": "error", "task_id": &self.task_id, "error": error,
        });
        println!("{}", json);
        let _ = std::io::stdout().flush();
    }
}