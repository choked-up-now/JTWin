use clap::Parser;
use jituan_core::core::torrent;
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(name = "jituan-p2p", about = "汲湍 P2P 引擎插件")]
struct Args {
    /// 下载链接
    #[arg(short, long)]
    url: String,
    /// 保存目录
    #[arg(short, long)]
    dir: String,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    let save_dir = PathBuf::from(&args.dir).to_string_lossy().to_string();

    let result = torrent::download_p2p(&args.url, &save_dir, |progress, status| {
        // 【核心协议】以 JSON 格式输出到 stdout 供主程序读取
        let json = serde_json::json!({
            "progress": progress,
            "status": status
        });
        println!("{}", json);
        use std::io::Write;
        std::io::stdout().flush().unwrap();
    }).await;

    if let Err(e) = result {
        eprintln!("❌ P2P 下载失败: {}", e);
        std::process::exit(1);
    }

    Ok(())
}