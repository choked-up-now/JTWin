use crate::core::ipc::protocol::Event;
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
    P2P(tokio::task::JoinHandle<()>),
}

pub struct TaskManager {
    tasks: Mutex<HashMap<String, TaskHandle>>,
    event_tx: broadcast::Sender<Event>,
    p2p_plugin_path: PathBuf,
}

impl TaskManager {
    pub fn new(event_tx: broadcast::Sender<Event>, p2p_plugin_path: PathBuf) -> Self {
        Self {
            tasks: Mutex::new(HashMap::new()),
            event_tx,
            p2p_plugin_path,
        }
    }

    pub async fn start_http(
        &self,
        task_id: String,
        url: String,
        dir: String,
        filename: String,
        use_mirror: bool,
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
                                let _ = event_tx.send(Event::Done {
                                    task_id: tid,
                                    path: path.to_string_lossy().to_string(),
                                });
                            }
                            Ok(Err(e)) => {
                                {
                                    let t = task_for_loop.lock().await;
                                    let _ = storage::save_task(&t).await;
                                }
                                let _ = event_tx.send(Event::Failed {
                                    task_id: tid,
                                    error: e.to_string(),
                                });
                            }
                            Err(join_err) => {
                                let _ = event_tx.send(Event::Failed {
                                    task_id: tid,
                                    error: format!("下载线程异常: {}", join_err),
                                });
                            }
                        }
                        break;
                    }
                    _ = tokio::time::sleep(Duration::from_millis(100)) => {
                        let (prog, status) = {
                            let t = task_for_loop.lock().await;
                            (
                                (t.progress() as f32) / 100.0,
                                format!("{:.2}/{:.2} MB",
                                    t.downloaded_bytes as f64 / 1024.0 / 1024.0,
                                    t.total_size as f64 / 1024.0 / 1024.0),
                            )
                        };
                        let _ = event_tx.send(Event::Progress {
                            task_id: tid.clone(),
                            progress: prog,
                            status,
                        });

                        if last_save.elapsed() >= Duration::from_secs(1) {
                            {
                                let t = task_for_loop.lock().await;
                                let _ = storage::save_task(&t).await;
                            }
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

    pub async fn start_p2p(&self, task_id: String, url: String, dir: String) -> Result<()> {
        if !self.p2p_plugin_path.exists() {
            bail!("P2P 插件未安装，请重新运行安装程序并勾选 P2P 引擎");
        }

        let mut child = tokio::process::Command::new(&self.p2p_plugin_path)
            .arg("--url").arg(&url)
            .arg("--dir").arg(&dir)
            .arg("--task-id").arg(&task_id)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .context("启动 P2P 插件失败")?;

        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| anyhow!("无法获取插件 stdout"))?;
        let event_tx = self.event_tx.clone();
        let tid = task_id.clone();
        let dir_for_done = dir.clone();

        let handle = tokio::spawn(async move {
            let mut reader = BufReader::new(stdout);
            let mut line = String::new();
            let mut got_terminal = false;

            loop {
                line.clear();
                match reader.read_line(&mut line).await {
                    Ok(0) => break,
                    Ok(_) => {
                        let l = line.trim();
                        if l.is_empty() {
                            continue;
                        }
                        let Ok(v) = serde_json::from_str::<serde_json::Value>(l) else {
                            continue;
                        };
                        let kind = v
                            .get("event")
                            .and_then(|x| x.as_str())
                            .unwrap_or("progress");
                        let ev_tid = v
                            .get("task_id")
                            .and_then(|x| x.as_str())
                            .unwrap_or(&tid)
                            .to_string();
                        match kind {
                            "done" => {
                                let path = v
                                    .get("path")
                                    .and_then(|x| x.as_str())
                                    .unwrap_or(&dir_for_done)
                                    .to_string();
                                let _ = event_tx.send(Event::Done { task_id: ev_tid, path });
                                got_terminal = true;
                            }
                            "error" => {
                                let error = v
                                    .get("error")
                                    .and_then(|x| x.as_str())
                                    .unwrap_or("P2P 引擎内部错误")
                                    .to_string();
                                let _ = event_tx.send(Event::Failed { task_id: ev_tid, error });
                                got_terminal = true;
                            }
                            _ => {
                                let progress = v
                                    .get("progress")
                                    .and_then(|x| x.as_f64())
                                    .unwrap_or(0.0) as f32;
                                let status = v
                                    .get("status")
                                    .and_then(|x| x.as_str())
                                    .unwrap_or("")
                                    .to_string();
                                let _ = event_tx.send(Event::Progress {
                                    task_id: ev_tid,
                                    progress,
                                    status,
                                });
                            }
                        }
                    }
                    Err(_) => break,
                }
            }

            let exit = child.wait().await;
            if !got_terminal {
                match exit {
                    Ok(s) if s.success() => {
                        let _ = event_tx.send(Event::Done {
                            task_id: tid,
                            path: dir_for_done,
                        });
                    }
                    Ok(s) => {
                        let _ = event_tx.send(Event::Failed {
                            task_id: tid,
                            error: format!("P2P 插件退出码 {:?}", s.code()),
                        });
                    }
                    Err(e) => {
                        let _ = event_tx.send(Event::Failed {
                            task_id: tid,
                            error: e.to_string(),
                        });
                    }
                }
            }
        });

        self.tasks.lock().await.insert(task_id, TaskHandle::P2P(handle));
        Ok(())
    }

    pub async fn run_post_action(&self, path: &Path) -> Result<Option<String>> {
        task::handle_post_download(path, true)
    }

    pub async fn shutdown_all(&self) {
        let mut map = self.tasks.lock().await;
        for (_, h) in map.drain() {
            match h {
                TaskHandle::Http(j) | TaskHandle::P2P(j) => j.abort(),
            }
        }
    }
}