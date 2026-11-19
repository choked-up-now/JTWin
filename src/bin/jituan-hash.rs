use clap::Parser;
use std::io::Write;
use std::process::Command;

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
    
    // 根据长度判断算法
    let algo = match expected_lower.len() {
        32 => "MD5",
        40 => "SHA1",
        64 => "SHA256",
        128 => "SHA512",
        _ => {
            let json = serde_json::json!({
                "event": "error", "task_id": tid, "error": "未知的哈希长度，无法确定算法"
            });
            println!("{}", json);
            std::process::exit(1);
        }
    };

    // 调用 Windows 自带的 certutil
    let output = Command::new("certutil")
        .args(["-hashfile", &args.file, algo])
        .output();

    match output {
        Ok(out) if out.status.success() => {
            let stdout_str = String::from_utf8_lossy(&out.stdout);
            
            // certutil 的输出通常在第 2 行（去掉换行和空格）
            let actual_hash = stdout_str
                .lines()
                .nth(1)
                .unwrap_or("")
                .replace(" ", "")
                .replace("\r", "")
                .replace("\n", "")
                .to_lowercase();

            let status = if actual_hash == expected_lower {
                serde_json::json!({ "status": "verified", "algorithm": algo, "hash": actual_hash })
            } else {
                serde_json::json!({ "status": "mismatch", "expected": args.expected, "actual": actual_hash })
            };

            let json = serde_json::json!({ "event": "done", "task_id": tid, "result": status });
            println!("{}", json);
        }
        _ => {
            let json = serde_json::json!({
                "event": "error", "task_id": tid, "error": "调用系统 certutil 失败或文件不存在"
            });
            println!("{}", json);
        }
    }
    let _ = std::io::stdout().flush();
}