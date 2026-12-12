// Copyright (C) 2026 choked-up-now
// SPDX-License-Identifier: AGPL-3.0-only

use crate::core::ipc::protocol::{Event, HashStatus, PluginLine};
use crate::core::task;
use anyhow::{Context, Result, anyhow, bail};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::{Mutex, broadcast};

/// 插件 stdout 单行 JSON 被解释后的动作。
/// 纯数据，便于在不拉起子进程的情况下做单元测试。
#[derive(Debug, Clone, PartialEq)]
enum Effect {
    /// 空行、非法 JSON、未知事件：忽略，不产生任何内核事件。
    Ignore,
    EmitProgress {
        task_id: String,
        progress: f32,
        status: String,
    },
    /// 只发一次 Failed，并把终态记为失败（绝不再发 Done）。
    EmitFailed { task_id: String, error: String },
    /// 不立即发事件，收尾时统一做哈希校验并发送 Done。
    FinishDone { task_id: String, path: String },
}

#[derive(Debug, Clone, PartialEq)]
enum Terminal {
    Done { task_id: String, path: String },
    Failed,
}

/// 只有成功终态才允许在收尾阶段发出 Event::Done。
fn terminal_of(effect: &Effect) -> Option<Terminal> {
    match effect {
        Effect::FinishDone { task_id, path } => Some(Terminal::Done {
            task_id: task_id.clone(),
            path: path.clone(),
        }),
        Effect::EmitFailed { .. } => Some(Terminal::Failed),
        _ => None,
    }
}

/// 把插件输出的一行文本翻译成「要发出的事件 + 是否进入终态」。
///
/// 解析与兼容策略统一由 `PluginLine::parse` 负责（error 别名、缺省 event 的旧格式、
/// 未知事件忽略）；这里只做契约行到内核 Effect 的映射，并补齐回退值：
/// - 缺 task_id 回退到 spawn 时传入的 id；
/// - 缺 path 回退到下载目录；
/// - 缺 error 回退到「插件内部错误」。
fn interpret(line: &str, fallback_task_id: &str, fallback_path: &str) -> Effect {
    let Some(parsed) = PluginLine::parse(line) else {
        return Effect::Ignore;
    };
    match parsed {
        PluginLine::Progress {
            task_id,
            progress,
            status,
        } => Effect::EmitProgress {
            task_id: task_id.unwrap_or_else(|| fallback_task_id.to_string()),
            progress,
            status,
        },
        PluginLine::Done { task_id, path } => Effect::FinishDone {
            task_id: task_id.unwrap_or_else(|| fallback_task_id.to_string()),
            path: path.unwrap_or_else(|| fallback_path.to_string()),
        },
        PluginLine::Failed { task_id, error } => Effect::EmitFailed {
            task_id: task_id.unwrap_or_else(|| fallback_task_id.to_string()),
            error: error.unwrap_or_else(|| "插件内部错误".to_string()),
        },
    }
}

/// `start_plugin` 的参数包：把 7 个位置参数收敛成一个具名结构体，
/// 避免调用点把同类型的 String / Option 传错顺序。
#[derive(Debug, Clone)]
pub struct StartPluginRequest {
    pub task_id: String,
    pub engine: String,
    pub url: String,
    pub dir: String,
    pub expected_hash: Option<String>,
    pub filename: Option<String>,
    pub use_mirror: Option<bool>,
}

enum TaskHandle {
    /// 已占位、尚未登记 JoinHandle（spawn 前的极短窗口）。
    Starting,
    Plugin(tokio::task::JoinHandle<()>),
}

pub struct TaskManager {
    tasks: Arc<Mutex<HashMap<String, TaskHandle>>>,
    event_tx: broadcast::Sender<Event>,
    exe_dir: PathBuf,
}

impl TaskManager {
    pub fn new(event_tx: broadcast::Sender<Event>, exe_dir: PathBuf) -> Self {
        Self {
            tasks: Arc::new(Mutex::new(HashMap::new())),
            event_tx,
            exe_dir,
        }
    }

    /// 终态确认后从任务表移除句柄（测试入口；实际回收走 release_from）。
    #[cfg(test)]
    async fn release_task(&self, task_id: &str) {
        Self::release_from(&self.tasks, task_id).await;
    }

    /// 供 spawned task 使用：它不能持有 &self（'static 约束），只持有 Arc。
    async fn release_from(tasks: &Arc<Mutex<HashMap<String, TaskHandle>>>, task_id: &str) {
        tasks.lock().await.remove(task_id);
    }

    /// 登记一个待启动任务；重复 id 拒绝，避免覆盖旧句柄使插件失控。
    async fn reserve_task(&self, task_id: &str) -> Result<()> {
        use std::collections::hash_map::Entry;
        let mut map = self.tasks.lock().await;
        match map.entry(task_id.to_string()) {
            Entry::Occupied(_) => bail!("任务 {} 已在运行中", task_id),
            Entry::Vacant(v) => {
                v.insert(TaskHandle::Starting);
            }
        }
        Ok(())
    }

    pub async fn start_plugin(&self, req: StartPluginRequest) -> Result<()> {
        let StartPluginRequest {
            task_id,
            engine,
            url,
            dir,
            expected_hash,
            filename,
            use_mirror,
        } = req;
        let engine = engine.as_str();

        let exe_name = if cfg!(windows) {
            format!("jituan-{}.exe", engine)
        } else {
            format!("jituan-{}", engine)
        };

        let plugin_path = self.exe_dir.join(exe_name);
        if !plugin_path.exists() {
            bail!("{} 插件未安装，请重新运行安装程序", engine);
        }

        let mut cmd = tokio::process::Command::new(&plugin_path);
        cmd.arg("--url")
            .arg(&url)
            .arg("--dir")
            .arg(&dir)
            .arg("--task-id")
            .arg(&task_id);

        if let Some(f) = filename {
            cmd.arg("--filename").arg(f);
        }
        if use_mirror == Some(true) {
            cmd.arg("--use-mirror");
        }

        let mut child = cmd
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .with_context(|| format!("启动 {} 插件失败", engine))?;

        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| anyhow!("无法获取插件 stdout"))?;
        let event_tx = self.event_tx.clone();
        let tid = task_id.clone();
        let dir_for_done = dir.clone();
        let exe_dir = self.exe_dir.clone();
        let tasks_for_task = self.tasks.clone();

        // spawn 前占位：保证 spawned task 的 release 一定发生在占位之后，
        // 避免「极快跑完先 remove、随后 insert 又塞回已完成句柄」的竞态。
        self.reserve_task(&task_id).await?;

        let handle = tokio::spawn(async move {
            let mut reader = BufReader::new(stdout);
            let mut line = String::new();
            let mut terminal: Option<Terminal> = None;

            loop {
                line.clear();
                match reader.read_line(&mut line).await {
                    Ok(0) => break,
                    Ok(_) => {
                        let effect = interpret(&line, &tid, &dir_for_done);
                        match &effect {
                            Effect::Ignore => continue,
                            Effect::EmitProgress {
                                task_id,
                                progress,
                                status,
                            } => {
                                let _ = event_tx.send(Event::Progress {
                                    task_id: task_id.clone(),
                                    progress: *progress,
                                    status: status.clone(),
                                });
                            }
                            Effect::EmitFailed { task_id, error } => {
                                let _ = event_tx.send(Event::Failed {
                                    task_id: task_id.clone(),
                                    error: error.clone(),
                                });
                            }
                            Effect::FinishDone { .. } => {}
                        }
                        if let Some(t) = terminal_of(&effect) {
                            terminal = Some(t);
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }

            let _ = child.wait().await;

            match terminal {
                Some(Terminal::Done { task_id, path }) => {
                    let hash_status = if let Some(exp) = expected_hash {
                        Self::run_hash_plugin(&exe_dir, Path::new(&path), &exp, &task_id).await
                    } else {
                        None
                    };
                    let _ = event_tx.send(Event::Done {
                        task_id,
                        path,
                        hash_status,
                    });
                }
                // 失败时 Failed 已发过，这里不再补发 Done，也不跑哈希校验。
                Some(Terminal::Failed) => {}
                None => {
                    let _ = event_tx.send(Event::Failed {
                        task_id: tid.clone(),
                        error: "插件意外退出".to_string(),
                    });
                }
            }

            // 终态已发出后才回收句柄；此处的 remove 一定晚于上面的占位。
            TaskManager::release_from(&tasks_for_task, &tid).await;
        });

        let mut map = self.tasks.lock().await;
        if let Some(slot) = map.get_mut(&task_id) {
            *slot = TaskHandle::Plugin(handle);
        }
        // 占位已不存在：任务极快跑完且终态已发，或关停路径已 drain。
        // 绝不 bail!——否则 dispatch 会补发一个 Event::Failed，
        // 把第 01 步修掉的「终态后再发反向终态」换个方向重演。
        Ok(())
    }

    async fn run_hash_plugin(
        exe_dir: &Path,
        file_path: &Path,
        expected: &str,
        task_id: &str,
    ) -> Option<HashStatus> {
        let hash_exe = if cfg!(windows) {
            exe_dir.join("jituan-hash.exe")
        } else {
            exe_dir.join("jituan-hash")
        };
        if !hash_exe.exists() {
            return None;
        }

        let output = tokio::process::Command::new(hash_exe)
            .arg("--file")
            .arg(file_path)
            .arg("--expected")
            .arg(expected)
            .arg("--task-id")
            .arg(task_id)
            .stdout(Stdio::piped())
            .output()
            .await
            .ok()?;

        let stdout_str = String::from_utf8_lossy(&output.stdout);
        let v = serde_json::from_str::<serde_json::Value>(stdout_str.trim()).ok()?;

        let result = v.get("result")?;
        let status_str = result.get("status").and_then(|x| x.as_str())?;

        if status_str == "verified" {
            Some(HashStatus::Verified {
                algorithm: result.get("algorithm")?.as_str()?.to_string(),
                hash: result.get("hash")?.as_str()?.to_string(),
            })
        } else if status_str == "mismatch" {
            Some(HashStatus::Mismatch {
                expected: result.get("expected")?.as_str()?.to_string(),
                actual: result.get("actual")?.as_str()?.to_string(),
            })
        } else {
            None
        }
    }

    pub async fn run_post_action(&self, path: &Path) -> Result<Option<String>> {
        task::handle_post_download(path, true)
    }

    pub async fn shutdown_all(&self) {
        let mut map = self.tasks.lock().await;
        for (_, h) in map.drain() {
            match h {
                TaskHandle::Starting => {}
                TaskHandle::Plugin(j) => j.abort(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TID: &str = "t1";
    const DIR: &str = "/downloads";

    fn prog() -> Effect {
        Effect::EmitProgress {
            task_id: TID.into(),
            progress: 0.5,
            status: "1.00/2.00 MB".into(),
        }
    }

    #[test]
    fn blank_invalid_and_empty_json_are_ignored() {
        assert_eq!(interpret("   ", TID, DIR), Effect::Ignore);
        assert_eq!(interpret("not json", TID, DIR), Effect::Ignore);
        assert_eq!(interpret("{}", TID, DIR), Effect::Ignore);
    }

    #[test]
    fn progress_line_is_parsed() {
        let line = r#"{"event":"progress","task_id":"t1","progress":0.5,"status":"1.00/2.00 MB"}"#;
        assert_eq!(interpret(line, TID, DIR), prog());
    }

    #[test]
    fn legacy_line_without_event_still_counts_as_progress() {
        let line = r#"{"task_id":"t1","progress":0.5,"status":"1.00/2.00 MB"}"#;
        assert_eq!(interpret(line, TID, DIR), prog());
    }

    #[test]
    fn unknown_event_is_not_swallowed_as_zero_progress() {
        let line = r#"{"event":"restarting","task_id":"t1"}"#;
        assert_eq!(interpret(line, TID, DIR), Effect::Ignore);
    }

    #[test]
    fn done_line_uses_reported_path() {
        let line = r#"{"event":"done","task_id":"t1","path":"/downloads/a.zip"}"#;
        assert_eq!(
            interpret(line, TID, DIR),
            Effect::FinishDone {
                task_id: TID.into(),
                path: "/downloads/a.zip".into(),
            }
        );
    }

    #[test]
    fn done_without_path_falls_back_to_download_dir() {
        let line = r#"{"event":"done","task_id":"t1"}"#;
        assert_eq!(
            interpret(line, TID, DIR),
            Effect::FinishDone {
                task_id: TID.into(),
                path: DIR.into(),
            }
        );
    }

    #[test]
    fn error_line_emits_failed_and_never_a_done_terminal() {
        let line = r#"{"event":"error","task_id":"t1","error":"boom"}"#;
        let effect = interpret(line, TID, DIR);
        assert_eq!(
            effect,
            Effect::EmitFailed {
                task_id: TID.into(),
                error: "boom".into(),
            }
        );
        assert_eq!(terminal_of(&effect), Some(Terminal::Failed));
        assert_ne!(
            terminal_of(&effect),
            Some(Terminal::Done {
                task_id: TID.into(),
                path: DIR.into(),
            })
        );
    }

    #[test]
    fn failed_alias_is_accepted() {
        let line = r#"{"event":"failed","task_id":"t1","error":"boom"}"#;
        assert_eq!(
            interpret(line, TID, DIR),
            Effect::EmitFailed {
                task_id: TID.into(),
                error: "boom".into(),
            }
        );
    }

    #[test]
    fn missing_task_id_falls_back_to_spawned_task_id() {
        let line = r#"{"event":"done","path":"/downloads/a.zip"}"#;
        assert_eq!(
            interpret(line, "fallback", DIR),
            Effect::FinishDone {
                task_id: "fallback".into(),
                path: "/downloads/a.zip".into(),
            }
        );
    }

    #[test]
    fn error_followed_by_eof_keeps_failed_terminal() {
        // 回归：旧实现把 error 记为 got_terminal=true，收尾又补发了一次 Done。
        let effects = vec![
            interpret(
                r#"{"event":"progress","task_id":"t1","progress":0.9,"status":""}"#,
                TID,
                DIR,
            ),
            interpret(
                r#"{"event":"error","task_id":"t1","error":"boom"}"#,
                TID,
                DIR,
            ),
        ];
        let mut terminal: Option<Terminal> = None;
        for e in &effects {
            if let Some(t) = terminal_of(e) {
                terminal = Some(t);
                break;
            }
        }
        assert_eq!(terminal, Some(Terminal::Failed));
    }

    fn test_manager() -> TaskManager {
        let (tx, _) = broadcast::channel::<Event>(16);
        TaskManager::new(tx, PathBuf::from("."))
    }

    fn dummy_handle() -> TaskHandle {
        TaskHandle::Plugin(tokio::spawn(async {}))
    }

    /// 表征：不存在的 id 反复回收不应 panic。
    #[tokio::test]
    async fn release_task_is_idempotent() {
        let m = test_manager();
        m.release_task("missing").await;
        m.release_task("missing").await;
        assert!(m.tasks.lock().await.is_empty());
    }

    /// 期望：终态后句柄被回收，长驻进程不再泄漏已完成的 JoinHandle。
    #[tokio::test]
    async fn release_task_removes_finished_handle() {
        let m = test_manager();
        m.tasks.lock().await.insert(TID.into(), dummy_handle());
        m.release_task(TID).await;
        assert!(m.tasks.lock().await.is_empty(), "终态后任务表应为空");
    }

    /// 表征：shutdown_all 清空任务表（关停路径不能被回收改动破坏）。
    #[tokio::test]
    async fn shutdown_all_drains_registered_handles() {
        let m = test_manager();
        {
            let mut t = m.tasks.lock().await;
            t.insert("a".into(), dummy_handle());
            t.insert("b".into(), dummy_handle());
        }
        m.shutdown_all().await;
        assert!(m.tasks.lock().await.is_empty());
    }

    /// 期望：重复 task_id 被拒绝，避免覆盖旧句柄使插件失控。
    #[tokio::test]
    async fn duplicate_task_id_is_rejected() {
        let m = test_manager();
        m.reserve_task(TID).await.unwrap();
        assert!(m.reserve_task(TID).await.is_err(), "重复 task_id 应被拒绝");
    }
}
