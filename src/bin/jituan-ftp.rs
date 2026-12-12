// Copyright (C) 2026 choked-up-now
// SPDX-License-Identifier: AGPL-3.0-only

use clap::Parser;
use futures_util::io::AsyncReadExt;
use jituan_core::core::ipc::plugin::{PluginArgs, PluginReporter};
use std::path::PathBuf;
use suppaftp::AsyncFtpStream;
use tokio::io::AsyncWriteExt;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args = PluginArgs::parse();
    let reporter = PluginReporter::new(args.task_id.clone());

    let result = run_ftp(&args.url, &args.dir, &reporter).await;

    match result {
        Ok(path) => {
            reporter.done(&path);
            Ok(())
        }
        Err(e) => {
            reporter.error(&e.to_string());
            eprintln!("FTP 下载失败: {}", e);
            std::process::exit(1);
        }
    }
}

async fn run_ftp(
    url_str: &str,
    save_dir: &str,
    reporter: &PluginReporter,
) -> anyhow::Result<String> {
    let parsed_url = url::Url::parse(url_str)?;
    let host = parsed_url
        .host_str()
        .ok_or_else(|| anyhow::anyhow!("FTP URL 缺少主机名"))?;
    let port = parsed_url.port().unwrap_or(21);
    let username = if parsed_url.username().is_empty() {
        "anonymous"
    } else {
        parsed_url.username()
    };
    let password = parsed_url.password().unwrap_or("anonymous@");

    let path_segments: Vec<&str> = parsed_url
        .path_segments()
        .map(|c| c.collect())
        .unwrap_or_default();
    let filename = path_segments.last().unwrap_or(&"download.bin");
    let remote_path = &parsed_url.path()[1..];

    let local_path = PathBuf::from(save_dir).join(filename);
    let local_path_str = local_path.to_string_lossy().to_string();

    reporter.progress(0.0, "正在连接 FTP 服务器...");

    let mut ftp = AsyncFtpStream::connect((host, port)).await?;
    ftp.login(username, password).await?;
    ftp.transfer_type(suppaftp::types::FileType::Binary).await?;

    let size = ftp.size(remote_path).await? as u64;

    let mut start_pos = if local_path.exists() {
        std::fs::metadata(&local_path)?.len()
    } else {
        0
    };

    if start_pos >= size {
        reporter.progress(1.0, "文件已完整");
        ftp.quit().await.ok();
        return Ok(local_path_str);
    }

    if start_pos > 0 {
        reporter.progress(
            start_pos as f32 / size as f32,
            &format!("断点恢复: {:.2}%", (start_pos as f32 / size as f32) * 100.0),
        );
        ftp.resume_transfer(start_pos as usize).await?;
    }

    let mut file = tokio::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&local_path)
        .await?;

    let mut stream = ftp.retr_as_stream(remote_path).await?;
    let mut buffer = [0u8; 16384];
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
            reporter.progress(
                progress,
                &format!(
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

    reporter.progress(1.0, "下载完成");
    Ok(local_path_str)
}
