use clap::Parser;
use jituan_core::core::{ipc::protocol::{Command, PROTOCOL_VERSION}, sys, task};
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::Duration;

#[derive(Parser, Debug)]
#[command(name = "汲湍 (jituan-cli)", version, about = "极致轻量多线程下载器 (IPC 客户端版)")]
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
        None => { eprintln!("错误：请提供下载链接"); return Ok(()); }
    };

    let save_dir = match args.output {
        Some(path) => PathBuf::from(path.trim_matches('"')),
        None => sys::get_download_dir(),
    };

    // 1. 连接主程序
    let mut stream = connect_to_core()?;
    let read_stream = stream.try_clone()?;
    let mut reader = BufReader::new(read_stream);

    // 2. 发送 Hello 握手
    let hello = serde_json::to_string(&Command::Hello { protocol_version: PROTOCOL_VERSION })?;
    writeln!(stream, "{}", hello)?;
    stream.flush()?;

    let mut line = String::new();
    reader.read_line(&mut line)?;
    if !line.contains("hello_ack") {
        anyhow::bail!("主程序协议握手失败");
    }

    // 3. 构造任务并发送
    let task_id = format!("cli-{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_millis());
    let engine = task::determine_engine(&raw_url);
    let file_name = task::extract_filename_from_url(&raw_url).unwrap_or_else(|| "download.bin".to_string());

    let cmd = if let Some(eng) = engine {
        Command::StartPlugin {
            task_id: task_id.clone(),
            engine: eng.to_string(),
            url: raw_url.clone(),
            dir: save_dir.to_string_lossy().to_string(),
            expected_hash: None,
        }
    } else {
        Command::StartDownload {
            task_id: task_id.clone(),
            url: raw_url.clone(),
            dir: save_dir.to_string_lossy().to_string(),
            filename: file_name.clone(),
            use_mirror: !args.no_mirror,
            expected_hash: None,
        }
    };

    let cmd_json = serde_json::to_string(&cmd)?;
    writeln!(stream, "{}", cmd_json)?;
    stream.flush()?;

    println!("任务已派发给后台引擎，等待下载...");

    // 4. 黑科技：轮询 .jtdl 文件获取进度
    let file_path = save_dir.join(&file_name);
    let meta_path = file_path.with_extension("jtdl");

    let mut last_pct = -1;
    let mut last_size = 0;

    loop {
        std::thread::sleep(Duration::from_millis(500));

        // 如果 .jtdl 消失了，说明下载完成或者被取消
        if !meta_path.exists() {
            if file_path.exists() {
                println!("\n下载完成: {}", file_path.display());
            } else {
                println!("\n任务异常中断");
            }
            break;
        }

        // 直接读取 .jtdl 里的 JSON 计算进度
        if let Ok(content) = std::fs::read_to_string(&meta_path) {
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(&content) {
                let downloaded = json.get("downloaded_bytes").and_then(|v| v.as_u64()).unwrap_or(0);
                let total = json.get("total_size").and_then(|v| v.as_u64()).unwrap_or(1);

                if downloaded != last_size {
                    last_size = downloaded;
                    let pct = (downloaded as f64 / total as f64 * 100.0) as i32;
                    if pct > last_pct {
                        print!("\r进度: {}% ({:.2}/{:.2} MB)", pct, downloaded as f64/1024.0/1024.0, total as f64/1024.0/1024.0);
                        std::io::stdout().flush().unwrap();
                        last_pct = pct;
                    }
                }
            }
        }
    }

    // 5. 执行动作
    if args.action && file_path.exists() {
        let action_cmd = Command::RunPostAction { path: file_path.to_string_lossy().to_string() };
        let json = serde_json::to_string(&action_cmd)?;
        writeln!(stream, "{}", json)?;
        stream.flush()?;
        println!("已通知后台执行后续动作");
    }

    Ok(())
}

fn connect_to_core() -> anyhow::Result<TcpStream> {
    let endpoint_path = sys::get_config_dir().join("core.endpoint");
    if let Ok(content) = std::fs::read_to_string(&endpoint_path) {
        if let Ok(addr) = content.trim().parse::<SocketAddr>() {
            if let Ok(stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(500)) {
                return Ok(stream);
            }
        }
    }

    // 连不上，拉起主程序
    let exe = std::env::current_exe()?.parent().unwrap().join(if cfg!(windows) { "jituan.exe" } else { "jituan" });
    if !exe.exists() {
        anyhow::bail!("找不到主程序: {}", exe.display());
    }
    std::process::Command::new(exe).arg("--no-gui").spawn()?;

    for _ in 0..50 {
        std::thread::sleep(Duration::from_millis(100));
        if let Ok(content) = std::fs::read_to_string(&endpoint_path) {
            if let Ok(addr) = content.trim().parse::<SocketAddr>() {
                if let Ok(stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(500)) {
                    return Ok(stream);
                }
            }
        }
    }
    anyhow::bail!("主程序启动超时")
}