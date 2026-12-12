// Copyright (C) 2026 choked-up-now
// SPDX-License-Identifier: AGPL-3.0-only

#![cfg_attr(all(target_os = "windows", not(test)), windows_subsystem = "windows")]

use anyhow::{Context, Result, bail};
use jituan_core::core::ipc::client::IpcClient;
use jituan_core::core::ipc::protocol::{Command, Event, PROTOCOL_VERSION};
use jituan_core::core::task::manager::{StartPluginRequest, TaskManager};
use jituan_core::core::{CURRENT_VERSION, sys};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Mutex, broadcast};

const ACCEPT_POLL_INTERVAL: Duration = Duration::from_secs(1);
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const IDLE_EXIT_GRACE: Duration = Duration::from_secs(30);

/// 已发出的终态事件索引（按 task_id 去重）。
/// broadcast 的 Lagged 会丢消息，终态被丢时 GUI 会永远停在"下载中"，
/// 因此连接落后时按此表补发。
#[derive(Default)]
struct TerminalReplay {
    by_task: HashMap<String, Event>,
}

impl TerminalReplay {
    /// 观察一条广播事件；只记录终态，按 task_id 去重（后来的覆盖先前的）。
    fn observe(&mut self, ev: &Event) {
        let task_id = match ev {
            Event::Done { task_id, .. } | Event::Failed { task_id, .. } => task_id.clone(),
            _ => return,
        };
        self.by_task.insert(task_id, ev.clone());
    }

    /// Lagged 时需要补发的终态事件。
    fn replay(&self) -> Vec<Event> {
        self.by_task.values().cloned().collect()
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    std::panic::set_hook(Box::new(|info| {
        let msg = format!(
            "Panic: {:?}\nLocation: {:?}",
            info.payload(),
            info.location()
        );
        sys::write_log("PANIC", &msg);
    }));

    if let Err(e) = run().await {
        sys::write_log("FATAL", &format!("启动失败: {:?}", e));
        return Err(e);
    }
    Ok(())
}

async fn run() -> Result<()> {
    let no_gui = std::env::args().any(|a| a == "--no-gui");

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
    let exe_dir = std::env::current_exe()?
        .parent()
        .context("无法获取程序目录")?
        .to_path_buf();
    let manager = Arc::new(TaskManager::new(event_tx.clone(), exe_dir));

    // 独立于慢消费者的观察者：只记终态、不做 socket IO，
    // 因此 GUI 落后时不会把终态一起丢掉。
    let replay_log = Arc::new(Mutex::new(TerminalReplay::default()));
    let observer_log = replay_log.clone();
    let mut observer_rx = event_tx.subscribe();
    let observer = tokio::spawn(async move {
        loop {
            match observer_rx.recv().await {
                Ok(ev) => observer_log.lock().await.observe(&ev),
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            }
        }
    });

    let active_connections = Arc::new(AtomicUsize::new(0));
    let last_disconnect = Arc::new(Mutex::new(Instant::now()));
    // 由 Shutdown 命令或空闲超时置位；主循环退出后统一走清理链，
    // 不再用 process::exit 跳过 shutdown_all / endpoint 清理。
    let shutdown_requested = Arc::new(AtomicBool::new(false));

    while !shutdown_requested.load(Ordering::SeqCst) {
        match tokio::time::timeout(ACCEPT_POLL_INTERVAL, listener.accept()).await {
            Ok(Ok((stream, _))) => {
                active_connections.fetch_add(1, Ordering::SeqCst);
                let manager = manager.clone();
                let event_tx = event_tx.clone();
                let conns = active_connections.clone();
                let last_disc = last_disconnect.clone();
                let shutdown_sig = shutdown_requested.clone();
                let replay_for_conn = replay_log.clone();
                tokio::spawn(async move {
                    if let Err(_e) =
                        handle_connection(stream, manager, event_tx, shutdown_sig, replay_for_conn)
                            .await
                    {}
                    conns.fetch_sub(1, Ordering::SeqCst);
                    *last_disc.lock().await = Instant::now();
                });
            }
            Ok(Err(_)) => break,
            Err(_) => {
                if shutdown_requested.load(Ordering::SeqCst) {
                    break;
                }
                if active_connections.load(Ordering::SeqCst) == 0 {
                    let last = *last_disconnect.lock().await;
                    if last.elapsed() >= IDLE_EXIT_GRACE {
                        shutdown_requested.store(true, Ordering::SeqCst);
                    }
                }
            }
        }
    }

    observer.abort();
    manager.shutdown_all().await;
    cleanup_endpoint_file();
    Ok(())
}

async fn handle_connection(
    stream: TcpStream,
    manager: Arc<TaskManager>,
    event_tx: broadcast::Sender<Event>,
    shutdown_requested: Arc<AtomicBool>,
    replay_log: Arc<Mutex<TerminalReplay>>,
) -> Result<()> {
    let (rh, mut wh) = stream.into_split();
    let mut reader = BufReader::new(rh);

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
        core_version: CURRENT_VERSION.to_string(),
    };
    let line = serde_json::to_string(&ack)?;
    wh.write_all(line.as_bytes()).await?;
    wh.write_all(b"\n").await?;
    wh.flush().await?;

    let mut rx = event_tx.subscribe();
    let replay_for_writer = replay_log.clone();
    let writer = tokio::spawn(async move {
        let mut w = wh;
        loop {
            match rx.recv().await {
                Ok(ev) => {
                    if send_event(&mut w, &ev).await.is_err() {
                        break;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    // 终态可能被丢；按独立观察者记录的索引补发。
                    // 先取走克隆的 Vec，不持锁跨 await。
                    let events = replay_for_writer.lock().await.replay();
                    for ev in events {
                        if send_event(&mut w, &ev).await.is_err() {
                            return;
                        }
                    }
                }
                Err(_) => break,
            }
        }
    });

    loop {
        match read_command(&mut reader).await {
            Ok(Some(cmd)) => {
                if matches!(cmd, Command::Shutdown) {
                    shutdown_requested.store(true, Ordering::SeqCst);
                    writer.abort();
                    break;
                }
                if let Err(e) = dispatch(cmd, &manager, &event_tx).await {
                    let _ = event_tx.send(Event::Fatal {
                        error: e.to_string(),
                    });
                }
            }
            // Ok(None) 仅表示 EOF；读错误与非法 JSON 同样断开连接。
            Ok(None) | Err(_) => break,
        }
    }

    writer.abort();
    Ok(())
}

async fn send_event<W: AsyncWriteExt + Unpin>(w: &mut W, ev: &Event) -> std::io::Result<()> {
    let Ok(line) = serde_json::to_string(ev) else {
        return Ok(());
    };
    w.write_all(line.as_bytes()).await?;
    w.write_all(b"\n").await?;
    w.flush().await
}

async fn dispatch(
    cmd: Command,
    manager: &TaskManager,
    event_tx: &broadcast::Sender<Event>,
) -> Result<()> {
    match cmd {
        Command::Hello { .. } => {}
        Command::StartPlugin {
            task_id,
            engine,
            url,
            dir,
            expected_hash,
            filename,
            use_mirror,
        } => {
            let fallback_id = task_id.clone();
            let req = StartPluginRequest {
                task_id,
                engine,
                url,
                dir,
                expected_hash,
                filename,
                use_mirror,
            };
            if let Err(e) = manager.start_plugin(req).await {
                let _ = event_tx.send(Event::Failed {
                    task_id: fallback_id,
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
        Command::CheckUpdate { .. } => {
            // 主程序不再负责检查更新，直接忽略
        }
        Command::InstallUpdate { .. } => {
            // 主程序不再负责安装更新，直接忽略
        }
        Command::Shutdown => {}
    }
    Ok(())
}

async fn read_command<R: AsyncBufReadExt + Unpin>(r: &mut R) -> Result<Option<Command>> {
    loop {
        let mut line = String::new();
        let n = r.read_line(&mut line).await?;
        if n == 0 {
            return Ok(None);
        }
        let trimmed = line.trim();
        // 空行忽略，继续读到下一条命令；Ok(None) 只保留 EOF 语义。
        if trimmed.is_empty() {
            continue;
        }
        return Ok(Some(serde_json::from_str(trimmed)?));
    }
}

fn endpoint_path() -> PathBuf {
    IpcClient::endpoint_path()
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

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(input: &str) -> BufReader<&[u8]> {
        BufReader::new(input.as_bytes())
    }

    /// 表征：EOF 时返回 None。
    #[tokio::test]
    async fn eof_returns_none() {
        let mut r = lines("");
        assert!(read_command(&mut r).await.unwrap().is_none());
    }

    /// 表征：非法 JSON 必须报错，不能被当成断连悄悄吞掉。
    #[tokio::test]
    async fn invalid_json_errors() {
        let mut r = lines("not json\n");
        assert!(read_command(&mut r).await.is_err());
    }

    /// 期望：空行应被忽略，继续读到下一条命令（插件侧对空行是 continue）。
    #[tokio::test]
    async fn blank_lines_are_skipped_before_command() {
        let mut r = lines("\n\n{\"cmd\":\"shutdown\"}\n");
        let cmd = read_command(&mut r).await.unwrap();
        assert!(
            matches!(cmd.as_ref(), Some(Command::Shutdown)),
            "空行应被忽略，实际: {:?}",
            cmd
        );
    }

    /// 期望：空行之后的有效命令仍能正常解析。
    #[tokio::test]
    async fn command_after_blank_line_still_parses() {
        let mut r = lines("\n{\"cmd\":\"hello\",\"protocol_version\":1}\n");
        let cmd = read_command(&mut r).await.unwrap();
        assert!(matches!(
            cmd,
            Some(Command::Hello {
                protocol_version: 1
            })
        ));
    }

    /// 表征：全是空行直到 EOF，仍返回 None。
    #[tokio::test]
    async fn blank_lines_then_eof_returns_none() {
        let mut r = lines("\n\n");
        assert!(read_command(&mut r).await.unwrap().is_none());
    }
}

#[cfg(test)]
mod replay_tests {
    use super::*;

    fn done(task_id: &str) -> Event {
        Event::Done {
            task_id: task_id.to_string(),
            path: "a.zip".to_string(),
            hash_status: None,
        }
    }

    fn failed(task_id: &str) -> Event {
        Event::Failed {
            task_id: task_id.to_string(),
            error: "boom".to_string(),
        }
    }

    fn progress(task_id: &str) -> Event {
        Event::Progress {
            task_id: task_id.to_string(),
            progress: 0.5,
            status: "1/2 MB".to_string(),
        }
    }

    /// 表征：空索引不补发任何东西。
    #[test]
    fn empty_replay_is_empty() {
        assert!(TerminalReplay::default().replay().is_empty());
    }

    /// 表征：进度事件不该被补发（补发进度只会把百分比拉回去）。
    #[test]
    fn progress_events_are_not_replayed() {
        let mut log = TerminalReplay::default();
        log.observe(&progress("t1"));
        log.observe(&progress("t2"));
        assert!(log.replay().is_empty());
    }

    /// 期望：Lagged 后能补发丢掉的终态事件，否则 GUI 永远停在"下载中"。
    #[test]
    fn terminal_events_are_replayable_after_lag() {
        let mut log = TerminalReplay::default();
        log.observe(&progress("t1"));
        log.observe(&done("t1"));
        log.observe(&progress("t2"));
        log.observe(&failed("t2"));

        let events = log.replay();
        assert_eq!(events.len(), 2, "两个终态都应可补发: {:?}", events);
        assert!(
            events
                .iter()
                .all(|e| matches!(e, Event::Done { .. } | Event::Failed { .. }))
        );
    }

    /// 期望：同一任务的终态按 task_id 去重，补发不重复刷屏。
    #[test]
    fn replay_is_deduped_by_task() {
        let mut log = TerminalReplay::default();
        log.observe(&failed("t1"));
        log.observe(&done("t1"));
        let events = log.replay();
        assert_eq!(events.len(), 1, "同一任务只保留一条终态: {:?}", events);
    }
}
