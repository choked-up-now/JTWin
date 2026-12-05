// Copyright (C) 2026 choked-up-now
// SPDX-License-Identifier: AGPL-3.0-only

use crate::core::http_client;
use crate::core::models::{Chunk, Task, TaskStatus};
use anyhow::{bail, Result};
use std::fs::OpenOptions;
use std::io::{Seek, SeekFrom, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::sync::{mpsc, Mutex};

pub async fn download_task(
    task: Arc<Mutex<Task>>,
    initial_workers: usize,
    max_workers: usize,
) -> Result<()> {
    let (_url, file_path, total_size, chunk_queue) = {
        let mut t = task.lock().await;
        t.status = TaskStatus::Downloading;
        let mut queue = Vec::new();
        for c in &t.chunks {
            if !c.is_finished { queue.push(c.clone()); }
        }
        (t.url.clone(), t.file_path.clone(), t.total_size, queue)
    };

    if chunk_queue.is_empty() {
        task.lock().await.status = TaskStatus::Completed;
        return Ok(());
    }

    let (tx, rx) = mpsc::channel::<Chunk>(chunk_queue.len() + 100);
    for chunk in chunk_queue { let _ = tx.send(chunk).await; }
    let rx = Arc::new(Mutex::new(rx));
    
    let task_clone = Arc::clone(&task);
    let tx_clone = tx.clone();
    let rx_clone = Arc::clone(&rx);
    let file_path_str = file_path.to_string_lossy().to_string();
    
    let active_workers = Arc::new(AtomicUsize::new(initial_workers));
    let target_workers = Arc::new(AtomicUsize::new(initial_workers));
    let fcontrol_errors = Arc::new(AtomicUsize::new(0));
    let is_done = Arc::new(AtomicUsize::new(0));

    let controller = tokio::spawn(async move {
        let mut last_downloaded = 0;
        let mut cooldown = 0;

        loop {
            tokio::time::sleep(Duration::from_secs(2)).await;
            let current_downloaded = { task_clone.lock().await.downloaded_bytes };
            let speed = current_downloaded - last_downloaded;
            last_downloaded = current_downloaded;

            if current_downloaded >= total_size || is_done.load(Ordering::Relaxed) > 0 {
                let _ = tx_clone.send(Chunk::new(999999, 0, 0)).await;
                break;
            }

            let mut target = target_workers.load(Ordering::Relaxed);
            let errors = fcontrol_errors.swap(0, Ordering::Relaxed);

            if cooldown > 0 { cooldown -= 1; continue; }
            if errors > 0 {
                target = (target / 2).max(1);
                cooldown = 3;
            } else if speed < 1024 * 100 && target < max_workers {
                target += 1;
            }

            target_workers.store(target, Ordering::Relaxed);
            
            let mut active = active_workers.load(Ordering::Relaxed);
            while active < target {
                let rx = Arc::clone(&rx_clone);
                let task = Arc::clone(&task_clone);
                let path = file_path_str.clone();
                let target_ref = Arc::clone(&target_workers);
                let active_ref = Arc::clone(&active_workers);
                let err_ref = Arc::clone(&fcontrol_errors);
                
                tokio::spawn(async move {
                    loop {
                        if active_ref.load(Ordering::Relaxed) > target_ref.load(Ordering::Relaxed) {
                            active_ref.fetch_sub(1, Ordering::Relaxed);
                            break;
                        }
                        let chunk_opt = { rx.lock().await.recv().await };
                        let chunk = match chunk_opt {
                            Some(c) if c.index == 999999 => break,
                            Some(c) => c,
                            None => break,
                        };
                        let mut success = false;
                        for _ in 0..3 {
                            if fetch_chunk(&task, &chunk, &path).await.is_ok() {
                                success = true; break;
                            }
                            tokio::time::sleep(Duration::from_millis(500)).await;
                        }
                        if !success { err_ref.fetch_add(1, Ordering::Relaxed); }
                    }
                });
                active += 1;
                active_workers.store(active, Ordering::Relaxed);
            }
        }
    });

    controller.await?;
    task.lock().await.status = TaskStatus::Completed;
    Ok(())
}

async fn fetch_chunk(task: &Arc<Mutex<Task>>, chunk: &Chunk, path: &str) -> Result<()> {
    let url = { task.lock().await.url.clone() };
    let range = format!("bytes={}-{}", chunk.start, chunk.end);
    
    let res = http_client::request("GET", &url, Some(&range)).await?;
    if res.status != 206 {
        bail!("服务器不支持 Range 请求或发生错误 (HTTP {})", res.status);
    }

    let mut file = OpenOptions::new().write(true).open(path)?;
    file.seek(SeekFrom::Start(chunk.start))?;

    let mut stream = res.stream;
    let mut buffer = [0u8; 8192];
    loop {
        let n = stream.read(&mut buffer).await?;
        if n == 0 { break; }
        file.write_all(&buffer[..n])?;
        
        let mut t = task.lock().await;
        t.downloaded_bytes += n as u64;
        if t.chunks[chunk.index].end == chunk.end {
            t.chunks[chunk.index].is_finished = true;
        }
    }
    Ok(())
}