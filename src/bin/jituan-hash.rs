// Copyright (C) 2026 choked-up-now
// SPDX-License-Identifier: AGPL-3.0-only
use clap::Parser;
use jituan_core::core::sys;
use std::io::Write;

#[derive(Parser, Debug)]
#[command(name = "jituan-hash", about = "汲湍 哈希校验插件")]
struct Args {
    #[arg(short, long)]
    file: String,
    #[arg(short, long)]
    expected: String,
    #[arg(long)]
    task_id: String,
}

fn main() {
    let args = Args::parse();
    let tid = args.task_id.clone();
    let expected_lower = args.expected.to_lowercase();

    let algo = match expected_lower.len() {
        32 => "MD5",
        40 => "SHA1",
        64 => "SHA256",
        128 => "SHA512",
        _ => {
            println!(
                "{}",
                serde_json::json!({ "event": "error", "task_id": tid, "error": "未知的哈希长度" })
            );
            std::process::exit(1);
        }
    };

    match sys::compute_hash(&args.file, algo) {
        Ok(actual_hash) => {
            let status = if actual_hash == expected_lower {
                serde_json::json!({ "status": "verified", "algorithm": algo, "hash": actual_hash })
            } else {
                serde_json::json!({ "status": "mismatch", "expected": args.expected, "actual": actual_hash })
            };
            println!(
                "{}",
                serde_json::json!({ "event": "done", "task_id": tid, "result": status })
            );
        }
        Err(e) => {
            println!(
                "{}",
                serde_json::json!({ "event": "error", "task_id": tid, "error": e })
            );
        }
    }
    let _ = std::io::stdout().flush();
}
