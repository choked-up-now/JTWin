// Copyright (C) 2026 choked-up-now
// SPDX-License-Identifier: AGPL-3.0-only

use crate::core::ipc::protocol::PluginLine;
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
        let line = PluginLine::Progress {
            task_id: Some(self.task_id.clone()),
            progress,
            status: status.to_string(),
        };
        println!("{}", format_line(&line));
        let _ = std::io::stdout().flush();
    }

    pub fn done(&self, path: &str) {
        let line = PluginLine::Done {
            task_id: Some(self.task_id.clone()),
            path: Some(path.to_string()),
        };
        println!("{}", format_line(&line));
        let _ = std::io::stdout().flush();
    }

    pub fn error(&self, error: &str) {
        let line = PluginLine::Failed {
            task_id: Some(self.task_id.clone()),
            error: Some(error.to_string()),
        };
        println!("{}", format_line(&line));
        let _ = std::io::stdout().flush();
    }
}

/// 把契约行序列化成写到 stdout 的一行 JSON。
/// 字段名与 tag 由 PluginLine 的 serde 定义约束，不再手工拼串。
fn format_line(line: &PluginLine) -> String {
    serde_json::to_string(line).unwrap_or_default()
}

#[cfg(test)]
mod reporter_tests {
    use super::*;

    /// 期望：progress 行按契约序列化，且能被内核侧 parse 无损读回。
    #[test]
    fn progress_line_roundtrips_through_contract() {
        let line = PluginLine::Progress {
            task_id: Some("t1".into()),
            progress: 0.5,
            status: "1.00/2.00 MB".into(),
        };
        let text = format_line(&line);
        assert!(
            text.contains("\"event\":\"progress\""),
            "契约 tag 应为 progress: {}",
            text
        );
        assert_eq!(
            PluginLine::parse(&text),
            Some(line),
            "应能无损读回: {}",
            text
        );
    }

    /// 期望：done 行按契约序列化，且能被内核侧 parse 无损读回。
    #[test]
    fn done_line_roundtrips_through_contract() {
        let line = PluginLine::Done {
            task_id: Some("t1".into()),
            path: Some("/downloads/a.zip".into()),
        };
        let text = format_line(&line);
        assert!(
            text.contains("\"event\":\"done\""),
            "契约 tag 应为 done: {}",
            text
        );
        assert_eq!(
            PluginLine::parse(&text),
            Some(line),
            "应能无损读回: {}",
            text
        );
    }

    /// 期望：失败行输出契约 tag failed（历史插件写 error，内核两种都吃），
    /// 且能被内核侧 parse 无损读回。
    #[test]
    fn failed_line_serializes_as_failed_tag() {
        let line = PluginLine::Failed {
            task_id: Some("t1".into()),
            error: Some("boom".into()),
        };
        let text = format_line(&line);
        assert!(
            text.contains("\"event\":\"failed\""),
            "契约 tag 应为 failed: {}",
            text
        );
        assert!(
            !text.contains("\"event\":\"error\""),
            "不应再输出历史别名: {}",
            text
        );
        assert_eq!(
            PluginLine::parse(&text),
            Some(line),
            "应能无损读回: {}",
            text
        );
    }
}
