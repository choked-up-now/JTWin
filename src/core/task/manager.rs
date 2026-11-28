// Copyright (C) 2026 choked-up-now
// SPDX-License-Identifier: AGPL-3.0-only
use crate::core::ipc::protocol::{Event, HashStatus};
use crate::core::models::Task;
use crate::core::{engine, mirror, storage, task};
use anyhow::{anyhow, bail, Context, Result};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::{broadcast, Mutex};

enum TaskHandle {
    Http(tokio::task::JoinHandle<()>),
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

    pub async fn start_http(
        &self,
        task_id: String,
        url: String,
        dir: String,
        filename: String,
        use_mirror: bool,
        expected_hash: Option<String>,
    ) -> Result<()> {
        engine::validate_download_url(&url)?;
        let final_url = if use_mirror {
            mirror::get_fastest_mirror(&url).await
        } else {
            url.clone()
        };

        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .user_agent("Mozilla/5.0")
            .build()
            .context("构建 HTTP 客户端失败")?;

        let file_path = Path::new(&dir).join(&filename);
        let meta_path = file_path.with_extension("jtdl");

        let task_arc: Arc<Mutex<Task>> = if meta_path.exists() {
            match storage::load_task(&meta_path).await {
                Ok(mut t) => {
                    t.url = final_url.clone();
                    t.file_path = file_path.clone();
                    Arc::new(Mutex::new(t))
                }
                Err(_) => {
                    let _ = tokio::fs::remove_file(&meta_path).await;
                    Self::create_new_task(&client, &final_url, &file_path, &task_id).await?
                }
            }
        } else {
            Self::create_new_task(&client, &final_url, &file_path, &task_id).await?
        };

        let event_tx = self.event_tx.clone();
        let tid = task_id.clone();
        let task_for_loop = task_arc.clone();
        let meta_for_loop = meta_path.clone();
        let exe_dir = self.exe_dir.clone();

        let handle = tokio::spawn(async move {
            {
                let t = task_for_loop.lock().await;
                let _ = storage::save_task(&t).await;
            }

            let mut dl_handle = tokio::spawn({
                let t = task_for_loop.clone();
                let c = client.clone();
                async move { engine::download_task(t, c, 4, 32).await }
            });

            let mut last_save = std::time::Instant::now();

            loop {
                tokio::select! {
                    res = &mut dl_handle => {
                        match res {
                            Ok(Ok(())) => {
                                let path = task_for_loop.lock().await.file_path.clone();
                                let _ = tokio::fs::remove_file(&meta_for_loop).await;
                                
                                // 如果配置了哈希，拉起 Hash 插件
                                let hash_status = if let Some(exp) = expected_hash {
                                    Self::run_hash_plugin(&exe_dir, &path, &exp, &tid).await
                                } else {
                                    None
                                };

                                let _ = event_tx.send(Event::Done { 
                                    task_id: tid, 
                                    path: path.to_string_lossy().to_string(), 
                                    hash_status 
                                });
                            }
                            Ok(Err(e)) => {
                                {
                                    let t = task_for_loop.lock().await;
                                    let _ = storage::save_task(&t).await;
                                }
                                let _ = event_tx.send(Event::Failed { task_id: tid, error: e.to_string() });
                            }
                            Err(join_err) => {
                                let _ = event_tx.send(Event::Failed { task_id: tid, error: format!("下载线程异常: {}", join_err) });
                            }
                        }
                        break;
                    }
                    _ = tokio::time::sleep(Duration::from_millis(100)) => {
                        let (prog, status) = {
                            let t = task_for_loop.lock().await;
                            (
                                (t.progress() as f32) / 100.0,
                                format!("{:.2}/{:.2} MB", t.downloaded_bytes as f64 / 1024.0 / 1024.0, t.total_size as f64 / 1024.0 / 1024.0),
                            )
                        };
                        let _ = event_tx.send(Event::Progress { task_id: tid.clone(), progress: prog, status });
                        
                        if last_save.elapsed() >= Duration::from_secs(1) {
                            let t = task_for_loop.lock().await;
                            let _ = storage::save_task(&t).await;
                            last_save = std::time::Instant::now();
                        }
                    }
                }
            }
        });

        self.tasks.lock().await.insert(task_id, TaskHandle::Http(handle));
        Ok(())
    }

    async fn create_new_task(
        client: &reqwest::Client,
        final_url: &str,
        file_path: &Path,
        task_id: &str,
    ) -> Result<Arc<Mutex<Task>>> {
        let res = client
            .get(final_url)
            .header("Range", "bytes=0-0")
            .send()
            .await
            .context("连接目标服务器失败")?;

        let total_size = if res.status() == reqwest::StatusCode::PARTIAL_CONTENT {
            res.headers()
                .get("content-range")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.split('/').nth(1))
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0)
        } else if res.status() == reqwest::StatusCode::OK {
            res.headers()
                .get("content-length")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0)
        } else {
            0
        };

        if total_size == 0 {
            bail!("服务器未返回有效文件大小 (HTTP {})", res.status());
        }

        {
            let f = std::fs::File::create(file_path).context("创建目标文件失败")?;
            f.set_len(total_size).context("预分配文件失败")?;
        }

        let t = Task::new(
            task_id.to_string(),
            final_url.to_string(),
            file_path.to_path_buf(),
            total_size,
        );
        Ok(Arc::new(Mutex::new(t)))
    }

    pub async fn start_plugin(
        &self,
        task_id: String,
        engine: &str,
        url: String,
        dir: String,
        expected_hash: Option<String>,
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

        let mut child = tokio::process::Command::new(&plugin_path)
            .arg("--url").arg(&url)
            .arg("--dir").arg(&dir)
            .arg("--task-id").arg(&task_id)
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
                TaskHandle::Http(j) | TaskHandle::Plugin(j) => j.abort(),
            }
        }
    }
}