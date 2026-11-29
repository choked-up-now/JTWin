// Copyright (C) 2026 choked-up-now
// SPDX-License-Identifier: AGPL-3.0-only

use clap::Parser;
use jituan_core::core::{engine, mirror, models::Task, storage, sys, task};
use std::io::Write;
use std::path::Path;
use std::sync::Arc;
use tokio::sync::Mutex;

#[derive(Parser, Debug)]
#[command(name = "jituan-http", about = "汲湍 HTTP 引擎插件")]
struct Args {
    #[arg(short, long)]
    url: String,
    #[arg(short, long)]
    dir: String,
    #[arg(long)]
    task_id: String,
    #[arg(long)]
    filename: String,
    #[arg(long, default_value_t = false)]
    use_mirror: bool,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let args = Args::parse();
    let tid = args.task_id.clone();
    let tid_cb = tid.clone();

    // 开启防休眠
    sys::prevent_sleep(true);

    let result = run_http(&args, move |progress, status| {
        let json = serde_json::json!({
            "event": "progress",
            "task_id": &tid_cb,
            "progress": progress,
            "status": status,
        });
        println!("{}", json);
        let _ = std::io::stdout().flush();
    }).await;

    // 解除防休眠
    sys::prevent_sleep(false);

    match result {
        Ok(path) => {
            println!("{}", serde_json::json!({
                "event": "done", "task_id": &tid, "path": path,
            }));
            let _ = std::io::stdout().flush();
            Ok(())
        }
        Err(e) => {
            println!("{}", serde_json::json!({
                "event": "error", "task_id": &tid, "error": e.to_string(),
            }));
            let _ = std::io::stdout().flush();
            eprintln!("HTTP 下载失败: {}", e);
            std::process::exit(1);
        }
    }
}

async fn run_http(
    args: &Args,
    progress_callback: impl Fn(f32, String) + Send + Sync + 'static,
) -> anyhow::Result<String> {
    task::validate_download_url(&args.url)?;

    let final_url = if args.use_mirror {
        mirror::get_fastest_mirror(&args.url).await
    } else {
        args.url.clone()
    };

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .user_agent("Mozilla/5.0")
        .build()?;

    let file_path = Path::new(&args.dir).join(&args.filename);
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
                create_new_task(&client, &final_url, &file_path, &args.task_id).await?
            }
        }
    } else {
        create_new_task(&client, &final_url, &file_path, &args.task_id).await?
    };

    let task_for_loop = task_arc.clone();
    let meta_for_loop = meta_path.clone();
    let path_for_done = file_path.clone();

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
                        let _ = tokio::fs::remove_file(&meta_for_loop).await;
                        progress_callback(1.0, "下载完成".to_string());
                        break;
                    }
                    Ok(Err(e)) => {
                        let t = task_for_loop.lock().await;
                        let _ = storage::save_task(&t).await;
                        return Err(e);
                    }
                    Err(join_err) => {
                        return Err(anyhow::anyhow!("下载线程异常: {}", join_err));
                    }
                }
            }
            _ = tokio::time::sleep(std::time::Duration::from_millis(100)) => {
                let (prog, status) = {
                    let t = task_for_loop.lock().await;
                    (
                        (t.progress() as f32) / 100.0,
                        format!("{:.2}/{:.2} MB", t.downloaded_bytes as f64 / 1024.0 / 1024.0, t.total_size as f64 / 1024.0 / 1024.0),
                    )
                };
                progress_callback(prog, status);

                if last_save.elapsed() >= std::time::Duration::from_secs(1) {
                    let t = task_for_loop.lock().await;
                    let _ = storage::save_task(&t).await;
                    last_save = std::time::Instant::now();
                }
            }
        }
    }

    Ok(path_for_done.to_string_lossy().to_string())
}

async fn create_new_task(
    client: &reqwest::Client,
    final_url: &str,
    file_path: &Path,
    task_id: &str,
) -> anyhow::Result<Arc<Mutex<Task>>> {
    let res = client.get(final_url).header("Range", "bytes=0-0").send().await?;
    let total_size = if res.status() == reqwest::StatusCode::PARTIAL_CONTENT {
        res.headers().get("content-range")
            .and_then(|v| v.to_str().ok()).and_then(|v| v.split('/').nth(1))
            .and_then(|v| v.parse::<u64>().ok()).unwrap_or(0)
    } else if res.status() == reqwest::StatusCode::OK {
        res.headers().get("content-length")
            .and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0)
    } else {
        0
    };

    if total_size == 0 {
        anyhow::bail!("服务器未返回有效文件大小 (HTTP {})", res.status());
    }

    // 【核心新增】磁盘空间预检
    if let Some(dir_path) = file_path.parent() {
        if let Some(free_space) = sys::get_free_space(dir_path) {
            if free_space < total_size {
                anyhow::bail!(
                    "磁盘空间不足，无法下载。\n需要: {:.2} MB\n剩余: {:.2} MB",
                    total_size as f64 / 1024.0 / 1024.0,
                    free_space as f64 / 1024.0 / 1024.0
                );
            }
        }
    }

    {
        let f = std::fs::File::create(file_path)?;
        f.set_len(total_size)?;
    }

    let t = Task::new(task_id.to_string(), final_url.to_string(), file_path.to_path_buf(), total_size);
    Ok(Arc::new(Mutex::new(t)))
}