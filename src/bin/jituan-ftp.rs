// Copyright (C) 2026 choked-up-now
// SPDX-License-Identifier: AGPL-3.0-only
use clap::Parser;
use std::io::Write;
use std::path::PathBuf;
use suppaftp::AsyncFtpStream;
use futures_util::io::AsyncReadExt;
use tokio::io::AsyncWriteExt;

#[derive(Parser, Debug)]
#[command(name = "jituan-ftp", about = "汲湍 FTP 引擎插件")]
struct Args {
    #[arg(short, long)]
    url: String,
    #[arg(short, long)]
    dir: String,
    #[arg(long)]
    task_id: String,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    let tid = args.task_id.clone();
    let tid_cb = tid.clone();

    let result = run_ftp(&args.url, &args.dir, move |progress, status| {
        let json = serde_json::json!({
            "event": "progress",
            "task_id": &tid_cb,
            "progress": progress,
            "status": status,
        });
        println!("{}", json);
        let _ = std::io::stdout().flush();
    }).await;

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
            eprintln!("FTP 下载失败: {}", e);
            std::process::exit(1);
        }
    }
}

async fn run_ftp(
    url_str: &str,
    save_dir: &str,
    progress_callback: impl Fn(f32, String),
) -> anyhow::Result<String> {
    let parsed_url = url::Url::parse(url_str)?;
    let host = parsed_url.host_str().ok_or_else(|| anyhow::anyhow!("FTP URL 缺少主机名"))?;
    let port = parsed_url.port().unwrap_or(21);
    let username = if parsed_url.username().is_empty() { "anonymous" } else { parsed_url.username() };
    let password = parsed_url.password().unwrap_or("anonymous@");
    
    // 提取文件名
    let path_segments: Vec<&str> = parsed_url.path_segments().map(|c| c.collect()).unwrap_or_default();
    let filename = path_segments.last().unwrap_or(&"download.bin");
    let remote_path = &parsed_url.path()[1..]; // 去掉开头的 '/'

    let local_path = PathBuf::from(save_dir).join(filename);
    let local_path_str = local_path.to_string_lossy().to_string();

    progress_callback(0.0, "正在连接 FTP 服务器...".to_string());

    // 连接并登录
    let mut ftp = AsyncFtpStream::connect((host, port)).await?;
    ftp.login(username, password).await?;
    ftp.transfer_type(suppaftp::types::FileType::Binary).await?;

    // 获取文件大小
    let size = ftp.size(remote_path).await? as u64;

    let mut start_pos = if local_path.exists() {
        std::fs::metadata(&local_path)?.len()
    } else {
        0
    };

    if start_pos >= size {
        progress_callback(1.0, "文件已完整".to_string());
        ftp.quit().await.ok();
        return Ok(local_path_str);
    }

    if start_pos > 0 {
        progress_callback(
            start_pos as f32 / size as f32,
            format!("断点恢复: {:.2}%", (start_pos as f32 / size as f32) * 100.0),
        );
        ftp.resume_transfer(start_pos as usize).await?;
    }

    let mut file = tokio::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&local_path)
        .await?;

    let mut stream = ftp.retr_as_stream(remote_path).await?;
    let mut buffer = [0u8; 16384]; // 16KB 缓冲区
    let mut last_pct = -1;

    loop {
        let n = stream.read(&mut buffer).await?;
        if n == 0 {
            break;
        }
        file.write_all(&buffer[..n]).await?;
        start_pos += n as u64;

        let progress = start_pos as f32 / size as f32;
        let pct = (progress * 100.0) as i32;
        if pct > last_pct {
            progress_callback(
                progress,
                format!(
                    "FTP 下载中: {:.2}/{:.2} MB",
                    start_pos as f64 / 1024.0 / 1024.0,
                    size as f64 / 1024.0 / 1024.0
                ),
            );
            last_pct = pct;
        }
    }

    ftp.finalize_retr_stream(stream).await?;
    ftp.quit().await.ok();

    progress_callback(1.0, "下载完成".to_string());
    Ok(local_path_str)
}