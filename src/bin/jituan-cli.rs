// Copyright (C) 2026 choked-up-now
// SPDX-License-Identifier: AGPL-3.0-only

use clap::Parser;
use jituan_core::core::{
    ipc::{client::IpcClient, protocol::Command},
    storage, sys, task,
};
use std::path::PathBuf;
use std::time::Duration;

#[derive(Parser, Debug)]
#[command(
    name = "汲湍 (jituan-cli)",
    version,
    about = "极致轻量多线程下载器 (IPC 客户端版)"
)]
struct Args {
    url: Option<String>,
    #[arg(short, long)]
    output: Option<String>,
    #[arg(long)]
    no_mirror: bool,
    #[arg(long)]
    action: bool,
}

fn main() -> anyhow::Result<()> {
    let args = Args::parse();

    let raw_url = match args.url {
        Some(u) => u,
        None => {
            eprintln!("错误：请提供下载链接");
            return Ok(());
        }
    };

    let save_dir = match args.output {
        Some(path) => PathBuf::from(path.trim_matches('"')),
        None => sys::get_download_dir(),
    };

    let mut client = IpcClient::connect()?;

    let task_id = format!(
        "cli-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis()
    );
    let engine = task::determine_engine(&raw_url).unwrap_or("http");
    let file_name =
        task::extract_filename_from_url(&raw_url).unwrap_or_else(|| "download.bin".to_string());

    let mut use_mirror = None;
    let mut filename = None;
    if engine == "http" {
        use_mirror = Some(!args.no_mirror);
        filename = Some(file_name.clone());
    }

    let cmd = Command::StartPlugin {
        task_id: task_id.clone(),
        engine: engine.to_string(),
        url: raw_url.clone(),
        dir: save_dir.to_string_lossy().to_string(),
        expected_hash: None,
        filename,
        use_mirror,
    };

    client.send(&cmd)?;

    println!("汲湍任务已派发给后台引擎，等待下载...");

    let file_path = save_dir.join(&file_name);
    let meta_path = storage::meta_path_for(&file_path);

    let mut last_pct = -1;
    let mut last_size = 0;

    loop {
        std::thread::sleep(Duration::from_millis(500));

        if !meta_path.exists() {
            if file_path.exists() {
                println!("\n下载完成: {}", file_path.display());
            } else {
                println!("\n任务异常中断");
            }
            break;
        }

        if let Ok(content) = std::fs::read_to_string(&meta_path) {
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(&content) {
                let downloaded = json
                    .get("downloaded_bytes")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                let total = json.get("total_size").and_then(|v| v.as_u64()).unwrap_or(1);

                if downloaded != last_size {
                    last_size = downloaded;
                    let pct = (downloaded as f64 / total as f64 * 100.0) as i32;
                    if pct > last_pct {
                        print!(
                            "\r进度: {}% ({:.2}/{:.2} MB)",
                            pct,
                            downloaded as f64 / 1024.0 / 1024.0,
                            total as f64 / 1024.0 / 1024.0
                        );
                        use std::io::Write;
                        std::io::stdout().flush().unwrap();
                        last_pct = pct;
                    }
                }
            }
        }
    }

    if args.action && file_path.exists() {
        let action_cmd = Command::RunPostAction {
            path: file_path.to_string_lossy().to_string(),
        };
        client.send(&action_cmd)?;
        println!("已通知后台执行后续动作");
    }

    Ok(())
}
