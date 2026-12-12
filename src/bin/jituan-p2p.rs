// Copyright (C) 2026 choked-up-now
// SPDX-License-Identifier: AGPL-3.0-only

use clap::Parser;
use jituan_core::core::{
    ipc::plugin::{PluginArgs, PluginReporter},
    torrent,
};
use std::path::PathBuf;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args = PluginArgs::parse();
    let reporter = PluginReporter::new(args.task_id.clone());
    let save_dir = PathBuf::from(&args.dir).to_string_lossy().to_string();

    // 克隆一份给闭包用，因为回调要求 'static
    let reporter_cb = reporter.clone();

    let result = torrent::download_p2p(&args.url, &save_dir, move |progress, status| {
        reporter_cb.progress(progress, &status);
    })
    .await;

    match result {
        Ok(()) => {
            reporter.done(&save_dir);
            Ok(())
        }
        Err(e) => {
            reporter.error(&e.to_string());
            eprintln!("P2P 下载失败: {}", e);
            std::process::exit(1);
        }
    }
}
