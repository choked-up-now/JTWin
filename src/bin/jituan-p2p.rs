// Copyright (C) 2026 choked-up-now
// SPDX-License-Identifier: AGPL-3.0-only
use clap::Parser;
use jituan_core::core::torrent;
use std::io::Write;
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(name = "jituan-p2p", about = "汲湍 P2P 引擎插件")]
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
    let save_dir = PathBuf::from(&args.dir).to_string_lossy().to_string();
    let tid = args.task_id.clone();
    let tid_cb = tid.clone();

    let result = torrent::download_p2p(&args.url, &save_dir, move |progress, status| {
        let json = serde_json::json!({
            "event": "progress",
            "task_id": &tid_cb,
            "progress": progress,
            "status": status,
        });
        println!("{}", json);
        let _ = std::io::stdout().flush();
    })
    .await;

    match result {
        Ok(()) => {
            println!(
                "{}",
                serde_json::json!({
                    "event": "done", "task_id": &tid, "path": &save_dir,
                })
            );
            let _ = std::io::stdout().flush();
            Ok(())
        }
        Err(e) => {
            println!(
                "{}",
                serde_json::json!({
                    "event": "error", "task_id": &tid, "error": e.to_string(),
                })
            );
            let _ = std::io::stdout().flush();
            eprintln!("P2P 下载失败: {}", e);
            std::process::exit(1);
        }
    }
}