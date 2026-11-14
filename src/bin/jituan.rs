#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use anyhow::{bail, Context, Result};
use jituan_core::core::ipc::protocol::{Command, Event, PROTOCOL_VERSION};
use jituan_core::core::task::manager::TaskManager;
use jituan_core::core::updater;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, Mutex};

const ACCEPT_POLL_INTERVAL: Duration = Duration::from_secs(1);
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const IDLE_EXIT_GRACE: Duration = Duration::from_secs(30);

#[tokio::main]
async fn main() -> Result<()> {
    // 捕获启动阶段的错误，防止 windows_subsystem = "windows" 导致静默失败无感知
    if let Err(e) = run().await {
        let mut log_path = dirs::config_dir().unwrap_or_else(|| std::env::current_dir().unwrap());
        log_path.push("JiTuan");
        let _ = std::fs::create_dir_all(&log_path);
        log_path.push("core_error.log");
        let _ = std::fs::write(&log_path, format!("启动失败: {:?}\n", e));
        return Err(e);
    }
    Ok(())
}

async fn run() -> Result<()> {
    let no_gui = std::env::args().any(|a| a == "--no-gui");

    // 若已有主程序在跑，拉起 GUI 后退出
    if let Some(addr) = read_endpoint_file() {
        if TcpStream::connect(addr).await.is_ok() {
            if !no_gui {
                let _ = launch_gui_plugin();
            }
            return Ok(());
        }
    }

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    write_endpoint_file(addr)?;

    if !no_gui {
        if let Err(e) = launch_gui_plugin() {
            cleanup_endpoint_file();
            return Err(e);
        }
    }

    let (event_tx, _) = broadcast::channel::<Event>(256);
    let manager = Arc::new(TaskManager::new(event_tx.clone(), p2p_plugin_path()?));
    let active_connections = Arc::new(AtomicUsize::new(0));
    let last_disconnect = Arc::new(Mutex::new(Instant::now()));
    let mut shutdown = false;

    while !shutdown {
        match tokio::time::timeout(ACCEPT_POLL_INTERVAL, listener.accept()).await {
            Ok(Ok((stream, _))) => {
                active_connections.fetch_add(1, Ordering::SeqCst);
                let manager = manager.clone();
                let event_tx = event_tx.clone();
                let conns = active_connections.clone();
                let last_disc = last_disconnect.clone();
                tokio::spawn(async move {
                    if let Err(_e) = handle_connection(stream, manager, event_tx).await {
                        // 连接处理错误静默忽略
                    }
                    conns.fetch_sub(1, Ordering::SeqCst);
                    *last_disc.lock().await = Instant::now();
                });
            }
            Ok(Err(_)) => {
                break;
            }
            Err(_) => {
                if active_connections.load(Ordering::SeqCst) == 0 {
                    let last = *last_disconnect.lock().await;
                    if last.elapsed() >= IDLE_EXIT_GRACE {
                        shutdown = true;
                    }
                }
            }
        }
    }

    manager.shutdown_all().await;
    cleanup_endpoint_file();
    Ok(())
}

async fn handle_connection(
    stream: TcpStream,
    manager: Arc<TaskManager>,
    event_tx: broadcast::Sender<Event>,
) -> Result<()> {
    let (rh, mut wh) = stream.into_split();
    let mut reader = BufReader::new(rh);

    // 握手阶段：超时 + 单独回 Fatal（不走 broadcast，避免误伤其他 GUI）
    let hello = tokio::time::timeout(HANDSHAKE_TIMEOUT, read_command(&mut reader)).await;
    let hello_ok = matches!(
        hello,
        Ok(Ok(Some(Command::Hello { protocol_version }))) if protocol_version == PROTOCOL_VERSION
    );

    if !hello_ok {
        let fatal = Event::Fatal {
            error: "主程序与界面协议版本不匹配，请重新安装".into(),
        };
        if let Ok(line) = serde_json::to_string(&fatal) {
            let _ = wh.write_all(line.as_bytes()).await;
            let _ = wh.write_all(b"\n").await;
            let _ = wh.flush().await;
        }
        bail!("协议握手失败");
    }

    let ack = Event::HelloAck {
        protocol_version: PROTOCOL_VERSION,
        core_version: updater::CURRENT_VERSION.to_string(),
    };
    let line = serde_json::to_string(&ack)?;
    wh.write_all(line.as_bytes()).await?;
    wh.write_all(b"\n").await?;
    wh.flush().await?;

    // 握手成功后：订阅 broadcast，把事件转发给这个 GUI
    let mut rx = event_tx.subscribe();
    let writer = tokio::spawn(async move {
        let mut w = wh;
        loop {
            match rx.recv().await {
                Ok(ev) => {
                    let Ok(line) = serde_json::to_string(&ev) else {
                        continue;
                    };
                    if w.write_all(line.as_bytes()).await.is_err() {
                        break;
                    }
                    if w.write_all(b"\n").await.is_err() {
                        break;
                    }
                    if w.flush().await.is_err() {
                        break;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            }
        }
    });

    // 命令循环：收到 Shutdown 直接退出进程，其余走 dispatch
    loop {
        match read_command(&mut reader).await {
            Ok(Some(cmd)) => {
                if matches!(cmd, Command::Shutdown) {
                    writer.abort();
                    std::process::exit(0);
                }
                if let Err(e) = dispatch(cmd, &manager, &event_tx).await {
                    let _ = event_tx.send(Event::Fatal {
                        error: e.to_string(),
                    });
                }
            }
            _ => break,
        }
    }

    writer.abort();
    Ok(())
}

async fn dispatch(
    cmd: Command,
    manager: &TaskManager,
    event_tx: &broadcast::Sender<Event>,
) -> Result<()> {
    match cmd {
        Command::Hello { .. } => {}
        Command::StartDownload {
            task_id,
            url,
            dir,
            filename,
            use_mirror,
        } => {
            if let Err(e) = manager
                .start_http(task_id.clone(), url, dir, filename, use_mirror)
                .await
            {
                let _ = event_tx.send(Event::Failed {
                    task_id,
                    error: e.to_string(),
                });
            }
        }
        Command::StartP2P { task_id, url, dir } => {
            if let Err(e) = manager.start_p2p(task_id.clone(), url, dir).await {
                let _ = event_tx.send(Event::Failed {
                    task_id,
                    error: e.to_string(),
                });
            }
        }
        Command::RunPostAction { path } => {
            let result = manager.run_post_action(Path::new(&path)).await;
            let (ok, message) = match result {
                Ok(Some(m)) => (true, m),
                Ok(None) => (true, "已执行".to_string()),
                Err(e) => (false, e.to_string()),
            };
            let _ = event_tx.send(Event::ActionDone { ok, message });
        }
        Command::CheckUpdate { allow_alpha } => {
            let available = updater::check_update(allow_alpha).await.unwrap_or(None);
            let _ = event_tx.send(Event::UpdateCheckResult { available });
        }
        Command::InstallUpdate { url } => {
            let _ = event_tx.send(Event::Restarting);
            tokio::time::sleep(Duration::from_millis(500)).await;
            let _ = updater::download_and_install(&url).await;
        }
        Command::Shutdown => {}
    }
    Ok(())
}

async fn read_command<R: AsyncBufReadExt + Unpin>(r: &mut R) -> Result<Option<Command>> {
    let mut line = String::new();
    let n = r.read_line(&mut line).await?;
    if n == 0 {
        return Ok(None);
    }
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    Ok(Some(serde_json::from_str(trimmed)?))
}

fn endpoint_path() -> PathBuf {
    let mut p = dirs::config_dir().unwrap_or_else(|| std::env::current_dir().unwrap());
    p.push("JiTuan");
    let _ = std::fs::create_dir_all(&p);
    p.push("core.endpoint");
    p
}

fn read_endpoint_file() -> Option<SocketAddr> {
    std::fs::read_to_string(endpoint_path())
        .ok()?
        .trim()
        .parse()
        .ok()
}

fn write_endpoint_file(addr: SocketAddr) -> Result<()> {
    std::fs::write(endpoint_path(), addr.to_string())?;
    Ok(())
}

fn cleanup_endpoint_file() {
    let _ = std::fs::remove_file(endpoint_path());
}

fn exe_dir() -> Result<PathBuf> {
    Ok(std::env::current_exe()?
        .parent()
        .context("无法获取程序目录")?
        .to_path_buf())
}

fn p2p_plugin_path() -> Result<PathBuf> {
    Ok(exe_dir()?.join(if cfg!(windows) {
        "jituan-p2p.exe"
    } else {
        "jituan-p2p"
    }))
}

fn launch_gui_plugin() -> Result<()> {
    let path = exe_dir()?.join(if cfg!(windows) {
        "jituan-gui.exe"
    } else {
        "jituan-gui"
    });
    if !path.exists() {
        bail!("找不到 GUI 插件 ({})，请重新安装", path.display());
    }
    tokio::process::Command::new(path)
        .spawn()
        .context("拉起 GUI 插件失败")?;
    Ok(())
}