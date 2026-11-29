// Copyright (C) 2026 choked-up-now
// SPDX-License-Identifier: AGPL-3.0-only

use crate::core::ipc::protocol::{Event, HashStatus};
use crate::core::task;
use anyhow::{anyhow, bail, Context, Result};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::{broadcast, Mutex};

enum TaskHandle {
    Plugin(tokio::task::JoinHandle<()>),
}

pub struct TaskManager {
    tasks: Mutex<HashMap<String, TaskHandle>>,
    event_tx: broadcast::Sender<Event>,
    exe_dir: PathBuf,
}

impl TaskManager {
    pub fn new(event_tx: broadcast::Sender<Event>, exe_dir: PathBuf) -> Self {
        Self {
            tasks: Mutex::new(HashMap::new()),
            event_tx,
            exe_dir,
        }
    }

    pub async fn start_plugin(
        &self,
        task_id: String,
        engine: &str,
        url: String,
        dir: String,
        expected_hash: Option<String>,
        filename: Option<String>,
        use_mirror: Option<bool>,
    ) -> Result<()> {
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
        cmd.arg("--url").arg(&url)
           .arg("--dir").arg(&dir)
           .arg("--task-id").arg(&task_id);

        if let Some(f) = filename {
            cmd.arg("--filename").arg(f);
        }
        if let Some(m) = use_mirror {
            if m { cmd.arg("--use-mirror"); }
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

        let handle = tokio::spawn(async move {
            let mut reader = BufReader::new(stdout);
            let mut line = String::new();
            let mut got_terminal = false;
            let mut final_path = dir_for_done.clone();

            loop {
                line.clear();
                match reader.read_line(&mut line).await {
                    Ok(0) => break,
                    Ok(_) => {
                        let l = line.trim();
                        if l.is_empty() { continue; }
                        let Ok(v) = serde_json::from_str::<serde_json::Value>(l) else { continue };
                        let kind = v.get("event").and_then(|x| x.as_str()).unwrap_or("progress");
                        let ev_tid = v.get("task_id").and_then(|x| x.as_str()).unwrap_or(&tid).to_string();
                        match kind {
                            "done" => {
                                final_path = v.get("path").and_then(|x| x.as_str()).unwrap_or(&dir_for_done).to_string();
                                got_terminal = true;
                                break;
                            }
                            "error" => {
                                let error = v.get("error").and_then(|x| x.as_str()).unwrap_or("插件内部错误").to_string();
                                let _ = event_tx.send(Event::Failed { task_id: ev_tid, error });
                                got_terminal = true;
                                break;
                            }
                            _ => {
                                let progress = v.get("progress").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
                                let status = v.get("status").and_then(|x| x.as_str()).unwrap_or("").to_string();
                                let _ = event_tx.send(Event::Progress { task_id: ev_tid, progress, status });
                            }
                        }
                    }
                    Err(_) => break,
                }
            }
            
            let _ = child.wait().await;
            
            if got_terminal {
                let hash_status = if let Some(exp) = expected_hash {
                    Self::run_hash_plugin(&exe_dir, Path::new(&final_path), &exp, &tid).await
                } else { 
                    None 
                };
                let _ = event_tx.send(Event::Done { task_id: tid, path: final_path, hash_status });
            } else {
                let _ = event_tx.send(Event::Failed { task_id: tid, error: "插件意外退出".to_string() });
            }
        });

        self.tasks.lock().await.insert(task_id, TaskHandle::Plugin(handle));
        Ok(())
    }

    async fn run_hash_plugin(exe_dir: &Path, file_path: &Path, expected: &str, task_id: &str) -> Option<HashStatus> {
        let hash_exe = if cfg!(windows) { exe_dir.join("jituan-hash.exe") } else { exe_dir.join("jituan-hash") };
        if !hash_exe.exists() { return None; }

        let output = tokio::process::Command::new(hash_exe)
            .arg("--file").arg(file_path)
            .arg("--expected").arg(expected)
            .arg("--task-id").arg(task_id)
            .stdout(Stdio::piped())
            .output()
            .await.ok()?;

        let stdout_str = String::from_utf8_lossy(&output.stdout);
        let v = serde_json::from_str::<serde_json::Value>(stdout_str.trim()).ok()?;
        
        let result = v.get("result")?;
        let status_str = result.get("status").and_then(|x| x.as_str())?;
        
        if status_str == "verified" {
            Some(HashStatus::Verified { 
                algorithm: result.get("algorithm")?.as_str()?.to_string(), 
                hash: result.get("hash")?.as_str()?.to_string() 
            })
        } else if status_str == "mismatch" {
            Some(HashStatus::Mismatch { 
                expected: result.get("expected")?.as_str()?.to_string(), 
                actual: result.get("actual")?.as_str()?.to_string() 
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
                TaskHandle::Plugin(j) => j.abort(),
            }
        }
    }
}