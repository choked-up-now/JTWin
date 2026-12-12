// Copyright (C) 2026 choked-up-now
// SPDX-License-Identifier: AGPL-3.0-only

use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u32 = 1;

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Command {
    Hello {
        protocol_version: u32,
    },
    StartPlugin {
        task_id: String,
        engine: String,
        url: String,
        dir: String,
        expected_hash: Option<String>,
        filename: Option<String>,
        use_mirror: Option<bool>,
    },
    RunPostAction {
        path: String,
    },
    CheckUpdate {
        allow_alpha: bool,
    },
    InstallUpdate {
        url: String,
    },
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

/// 插件 stdout 单行 JSON 的强类型契约。
/// 内核（manager::interpret）与插件（PluginReporter）共用这一份定义，
/// 不再各自用 serde_json::Value / json! 手工拼字段。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum PluginLine {
    Progress {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        task_id: Option<String>,
        #[serde(default)]
        progress: f32,
        #[serde(default)]
        status: String,
    },
    Done {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        task_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        path: Option<String>,
    },
    #[serde(alias = "error")]
    Failed {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        task_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
}

impl PluginLine {
    /// 解析插件输出的一行。
    ///
    /// 兼容策略（与内核旧 interpret 对齐）：
    /// - `event=error` 是 `Failed` 的历史别名；
    /// - 缺省 `event` 但带 `progress` / `status` 的旧格式仍按进度处理；
    /// - 空行、非法 JSON、其余未知事件一律忽略。
    pub fn parse(line: &str) -> Option<Self> {
        let l = line.trim();
        if l.is_empty() {
            return None;
        }
        if let Ok(parsed) = serde_json::from_str::<PluginLine>(l) {
            return Some(parsed);
        }

        // 旧格式：缺省 event 但带 progress / status 的行，补上 tag 再解析。
        let Ok(mut v) = serde_json::from_str::<serde_json::Value>(l) else {
            return None;
        };
        let obj = v.as_object_mut()?;
        if obj.contains_key("event") {
            return None;
        }
        if !obj.contains_key("progress") && !obj.contains_key("status") {
            return None;
        }
        obj.insert(
            "event".to_string(),
            serde_json::Value::String("progress".to_string()),
        );
        serde_json::from_value(v).ok()
    }
}

#[cfg(test)]
mod line_tests {
    use super::*;

    /// 表征：空行、非法 JSON、未知事件都忽略，不产生任何内核事件。
    #[test]
    fn blank_invalid_and_unknown_events_are_ignored() {
        assert_eq!(PluginLine::parse("   "), None);
        assert_eq!(PluginLine::parse("not json"), None);
        assert_eq!(
            PluginLine::parse(r#"{"event":"restarting","task_id":"t1"}"#),
            None
        );
    }

    /// 表征：progress 行按强类型解析，字段不丢。
    #[test]
    fn progress_roundtrip() {
        let line = r#"{"event":"progress","task_id":"t1","progress":0.5,"status":"1.00/2.00 MB"}"#;
        assert_eq!(
            PluginLine::parse(line),
            Some(PluginLine::Progress {
                task_id: Some("t1".into()),
                progress: 0.5,
                status: "1.00/2.00 MB".into(),
            })
        );
    }

    /// 表征：done 行使用插件报告的路径。
    #[test]
    fn done_uses_reported_path() {
        let line = r#"{"event":"done","task_id":"t1","path":"/downloads/a.zip"}"#;
        assert_eq!(
            PluginLine::parse(line),
            Some(PluginLine::Done {
                task_id: Some("t1".into()),
                path: Some("/downloads/a.zip".into()),
            })
        );
    }

    /// 表征：failed 行本身能解析。
    #[test]
    fn failed_line_is_parsed() {
        let line = r#"{"event":"failed","task_id":"t1","error":"boom"}"#;
        assert_eq!(
            PluginLine::parse(line),
            Some(PluginLine::Failed {
                task_id: Some("t1".into()),
                error: Some("boom".into()),
            })
        );
    }

    /// 期望：历史插件写的是 event=error，内核侧事件名是 Failed，两者应等价。
    #[test]
    fn error_alias_is_accepted_as_failed() {
        let line = r#"{"event":"error","task_id":"t1","error":"boom"}"#;
        assert_eq!(
            PluginLine::parse(line),
            Some(PluginLine::Failed {
                task_id: Some("t1".into()),
                error: Some("boom".into()),
            })
        );
    }

    /// 期望：缺省 event 但带 progress / status 的旧格式仍按进度处理。
    #[test]
    fn legacy_line_without_event_is_progress() {
        let line = r#"{"task_id":"t1","progress":0.5,"status":"1.00/2.00 MB"}"#;
        assert_eq!(
            PluginLine::parse(line),
            Some(PluginLine::Progress {
                task_id: Some("t1".into()),
                progress: 0.5,
                status: "1.00/2.00 MB".into(),
            })
        );
    }
}
