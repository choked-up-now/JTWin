// Copyright (C) 2026 choked-up-now
// SPDX-License-Identifier: AGPL-3.0-only

use crate::core::download;
use crate::core::models::{Chunk, Task};
use anyhow::{Result, bail};
use futures_util::StreamExt;
use reqwest::header::RANGE;
use std::fs::OpenOptions;
use std::io::{Seek, SeekFrom, Write};
use std::sync::Arc;
use tokio::sync::Mutex;

pub async fn download_task(
    task: Arc<Mutex<Task>>,
    client: reqwest::Client,
    initial_workers: usize,
    max_workers: usize,
) -> Result<()> {
    download::scheduler::run(
        task,
        initial_workers,
        max_workers,
        move |task, chunk, path| {
            let client = client.clone();
            async move { fetch_chunk(&client, &task, &chunk, &path).await }
        },
    )
    .await
}

async fn fetch_chunk(
    client: &reqwest::Client,
    task: &Arc<Mutex<Task>>,
    chunk: &Chunk,
    path: &str,
) -> Result<()> {
    let url = { task.lock().await.url.clone() };
    let range_header = format!("bytes={}-{}", chunk.start, chunk.end);
    let res = client.get(&url).header(RANGE, range_header).send().await?;

    if res.status() == reqwest::StatusCode::TOO_MANY_REQUESTS
        || res.status() == reqwest::StatusCode::FORBIDDEN
    {
        bail!("触发了服务器限流或防盗链");
    }
    if res.status() != reqwest::StatusCode::PARTIAL_CONTENT {
        bail!("服务器不支持 Range 请求");
    }

    let expected = chunk.end - chunk.start + 1;
    let mut file = OpenOptions::new().write(true).open(path)?;
    file.seek(SeekFrom::Start(chunk.start))?;

    let mut stream = res.bytes_stream();
    let mut written = 0u64;
    while let Some(item) = stream.next().await {
        let data = item?;
        file.write_all(&data)?;
        written += data.len() as u64;
        if written > expected {
            bail!("响应体超出块范围");
        }
    }
    if written != expected {
        bail!(
            "响应体不完整: 期望 {} 字节，实际 {} 字节",
            expected,
            written
        );
    }

    // 只有整块完整落盘，才累加进度并标记完成。
    let mut t = task.lock().await;
    t.downloaded_bytes += written;
    t.chunks[chunk.index].is_finished = true;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Duration;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    static SEQ: AtomicU64 = AtomicU64::new(0);

    #[derive(Clone, Copy)]
    enum Mode {
        Ok,
        AlwaysFail,
        Truncate,
    }

    struct TempDir(std::path::PathBuf);

    impl TempDir {
        fn new() -> Self {
            let id = SEQ.fetch_add(1, Ordering::SeqCst);
            let dir = std::env::temp_dir().join(format!(
                "jituan-engine-test-{}-{}",
                std::process::id(),
                id
            ));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn path(&self) -> std::path::PathBuf {
            self.0.join("file.bin")
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// 极简 HTTP/1.1 服务器，按 mode 构造响应，用于脱开公网测调度器行为。
    async fn spawn_server(mode: Mode) -> (String, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            loop {
                let (mut sock, _) = match listener.accept().await {
                    Ok(v) => v,
                    Err(_) => break,
                };
                let mut buf = Vec::new();
                let mut byte = [0u8; 1];
                loop {
                    match sock.read(&mut byte).await {
                        Ok(0) => break,
                        Ok(_) => {
                            buf.push(byte[0]);
                            if buf.ends_with(b"\r\n\r\n") {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
                let head = match mode {
                    Mode::Ok | Mode::Truncate => {
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: 8\r\nConnection: close\r\n\r\n"
                    }
                    Mode::AlwaysFail => {
                        "HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    }
                };
                if sock.write_all(head.as_bytes()).await.is_err() {
                    continue;
                }
                match mode {
                    Mode::Ok => {
                        let _ = sock.write_all(&[1u8; 8]).await;
                    }
                    // 声明 8 字节却只给 3 字节就断开，模拟传输中途失败。
                    Mode::Truncate => {
                        let _ = sock.write_all(&[1u8; 3]).await;
                    }
                    Mode::AlwaysFail => {}
                }
            }
        });
        (format!("http://{}/file.bin", addr), handle)
    }

    fn test_client() -> reqwest::Client {
        // 显式禁用代理，避免环境里的 HTTP_PROXY 把 127.0.0.1 也带走。
        reqwest::Client::builder().no_proxy().build().unwrap()
    }

    fn make_task(dir: &TempDir, url: &str) -> Arc<Mutex<Task>> {
        let path = dir.path();
        let f = std::fs::File::create(&path).unwrap();
        f.set_len(8).unwrap();
        Arc::new(Mutex::new(Task::new(
            "t".to_string(),
            url.to_string(),
            path,
            8,
        )))
    }

    /// 表征测试：正常小任务能跑完，字节与块状态都对。
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn small_task_completes_with_all_chunks_finished() {
        let dir = TempDir::new();
        let (url, server) = spawn_server(Mode::Ok).await;
        let task = make_task(&dir, &url);

        let res = tokio::time::timeout(
            Duration::from_secs(8),
            download_task(task.clone(), test_client(), 1, 4),
        )
        .await;
        let ok = matches!(&res, Ok(Ok(())));
        assert!(ok, "正常下载应成功完成: {:?}", res);

        let t = task.lock().await;
        assert_eq!(t.downloaded_bytes, 8);
        assert!(t.chunks[0].is_finished);
        drop(t);
        assert_eq!(std::fs::read(dir.path()).unwrap(), vec![1u8; 8]);
        server.abort();
    }

    /// 期望：某块持续失败时明确返回错误，既不挂起，也不报告成功。
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn persistent_range_failure_does_not_report_success() {
        let dir = TempDir::new();
        let (url, server) = spawn_server(Mode::AlwaysFail).await;
        let task = make_task(&dir, &url);

        let res = tokio::time::timeout(
            Duration::from_secs(6),
            download_task(task.clone(), test_client(), 1, 4),
        )
        .await;
        match &res {
            Ok(Err(_)) => {}
            Ok(Ok(())) => panic!("服务器持续失败却报告了下载成功"),
            Err(_) => panic!("服务器持续失败时调度器不应挂起"),
        }
        server.abort();
    }

    /// 期望：响应中途断开时不得把块标记为已完成，否则续传会跳过缺块。
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn truncated_response_does_not_mark_chunk_finished() {
        let dir = TempDir::new();
        let (url, server) = spawn_server(Mode::Truncate).await;
        let task = make_task(&dir, &url);

        let _ = tokio::time::timeout(
            Duration::from_secs(6),
            download_task(task.clone(), test_client(), 1, 4),
        )
        .await;

        let t = task.lock().await;
        assert!(
            !t.chunks[0].is_finished,
            "响应中途断开时不能把块标记为已完成，否则续传会跳过缺块"
        );
        drop(t);
        server.abort();
    }
}
