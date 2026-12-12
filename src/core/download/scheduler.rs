// Copyright (C) 2026 choked-up-now
// SPDX-License-Identifier: AGPL-3.0-only

//! 两个下载引擎共用的调度器：块队列、重试、AIMD 并发控制、终止条件。
//! 与具体 HTTP 栈的差异由 `fetch` 回调注入。

use super::aimd;
use crate::core::models::{Chunk, Task, TaskStatus};
use anyhow::{Result, bail};
use std::collections::VecDeque;
use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;
use tokio::sync::{Mutex, Notify};

/// 单个块最多尝试次数；用尽后终止整个任务，不再挂起。
const MAX_CHUNK_ATTEMPTS: usize = 3;
const RETRY_DELAY: Duration = Duration::from_millis(500);
/// 队列空时的等待上限，兼作唤醒丢失的兜底。
const WORKER_IDLE_TIMEOUT: Duration = Duration::from_millis(200);
const CONTROL_INTERVAL: Duration = Duration::from_secs(2);

#[derive(Clone)]
struct WorkItem {
    chunk: Chunk,
    attempts: usize,
}

struct Shared {
    /// 待处理块。取一项后立即释放锁，绝不跨 await 持有。
    pending: Mutex<VecDeque<WorkItem>>,
    notify: Notify,
    /// 尚未成功完成的块数（含在途与待处理）。
    remaining: AtomicUsize,
    /// 任一工人遇到不可恢复失败，或收尾时置位，要求所有工人退出。
    stop: AtomicBool,
    /// 本控制周期内的失败计数，供 AIMD 降速。
    errors: AtomicUsize,
    /// 首个不可恢复失败的具体原因，收尾时带给调用方。
    failure: Mutex<Option<String>>,
    active_workers: AtomicUsize,
    target_workers: AtomicUsize,
}

/// 拉取一个块的实现，由各引擎注入；`path` 为目标文件的完整路径。
pub async fn run<F, Fut>(
    task: Arc<Mutex<Task>>,
    initial_workers: usize,
    max_workers: usize,
    fetch: F,
) -> Result<()>
where
    F: Fn(Arc<Mutex<Task>>, Chunk, Arc<str>) -> Fut + Clone + Send + Sync + 'static,
    Fut: Future<Output = Result<()>> + Send + 'static,
{
    let (file_path, total_size, chunk_queue) = {
        let mut t = task.lock().await;
        t.status = TaskStatus::Downloading;
        let mut queue = Vec::new();
        for c in &t.chunks {
            if !c.is_finished {
                queue.push(c.clone());
            }
        }
        (t.file_path.clone(), t.total_size, queue)
    };

    if chunk_queue.is_empty() {
        task.lock().await.status = TaskStatus::Completed;
        return Ok(());
    }

    let remaining = chunk_queue.len();
    let shared = Arc::new(Shared {
        pending: Mutex::new(
            chunk_queue
                .into_iter()
                .map(|chunk| WorkItem { chunk, attempts: 0 })
                .collect(),
        ),
        notify: Notify::new(),
        remaining: AtomicUsize::new(remaining),
        stop: AtomicBool::new(false),
        errors: AtomicUsize::new(0),
        failure: Mutex::new(None),
        active_workers: AtomicUsize::new(0),
        target_workers: AtomicUsize::new(initial_workers),
    });
    let path: Arc<str> = Arc::from(&*file_path.to_string_lossy());

    let controller = tokio::spawn({
        let task_ctrl = Arc::clone(&task);
        let shared_ctrl = Arc::clone(&shared);
        let fetch_ctrl = fetch.clone();
        let path_ctrl = Arc::clone(&path);
        async move {
            let mut last_downloaded = 0u64;
            let mut cooldown = 0;

            loop {
                tokio::time::sleep(CONTROL_INTERVAL).await;
                let current_downloaded = task_ctrl.lock().await.downloaded_bytes;
                let speed = current_downloaded.saturating_sub(last_downloaded);
                last_downloaded = current_downloaded;

                if shared_ctrl.remaining.load(Ordering::Relaxed) == 0
                    || shared_ctrl.stop.load(Ordering::Relaxed)
                    || current_downloaded >= total_size
                {
                    break;
                }

                let current = shared_ctrl.target_workers.load(Ordering::Relaxed);
                // 先取走错误计数再判断 cooldown，避免把本轮错误丢掉。
                let errors = shared_ctrl.errors.swap(0, Ordering::Relaxed);
                let target =
                    aimd::adjust_target(current, max_workers, speed, errors, &mut cooldown);
                shared_ctrl.target_workers.store(target, Ordering::Relaxed);

                let mut active = shared_ctrl.active_workers.load(Ordering::Relaxed);
                while active < target {
                    spawn_worker::<F, Fut>(&shared_ctrl, &task_ctrl, &path_ctrl, &fetch_ctrl);
                    active += 1;
                    shared_ctrl.active_workers.store(active, Ordering::Relaxed);
                }
            }

            shared_ctrl.stop.store(true, Ordering::Relaxed);
            shared_ctrl.notify.notify_waiters();
        }
    });

    controller.await?;

    if shared.remaining.load(Ordering::Relaxed) != 0 {
        task.lock().await.status = TaskStatus::Failed;
        let reason: Option<String> = shared.failure.lock().await.clone();
        match reason {
            Some(r) => bail!("下载失败: {}", r),
            None => bail!("存在未能完成的下载块"),
        }
    }
    task.lock().await.status = TaskStatus::Completed;
    Ok(())
}

fn spawn_worker<F, Fut>(shared: &Arc<Shared>, task: &Arc<Mutex<Task>>, path: &Arc<str>, fetch: &F)
where
    F: Fn(Arc<Mutex<Task>>, Chunk, Arc<str>) -> Fut + Clone + Send + Sync + 'static,
    Fut: Future<Output = Result<()>> + Send + 'static,
{
    let shared = Arc::clone(shared);
    let task = Arc::clone(task);
    let path = Arc::clone(path);
    let fetch = fetch.clone();

    tokio::spawn(async move {
        loop {
            if shared.stop.load(Ordering::Relaxed) {
                break;
            }
            if shared.active_workers.load(Ordering::Relaxed)
                > shared.target_workers.load(Ordering::Relaxed)
            {
                shared.active_workers.fetch_sub(1, Ordering::Relaxed);
                break;
            }

            let item = { shared.pending.lock().await.pop_front() };
            let item = match item {
                Some(v) => v,
                None => {
                    if shared.remaining.load(Ordering::Relaxed) == 0 {
                        break;
                    }
                    let _ =
                        tokio::time::timeout(WORKER_IDLE_TIMEOUT, shared.notify.notified()).await;
                    continue;
                }
            };

            let WorkItem { chunk, attempts } = item;
            match fetch(task.clone(), chunk.clone(), Arc::clone(&path)).await {
                Ok(()) => {
                    shared.remaining.fetch_sub(1, Ordering::Relaxed);
                }
                Err(e) => {
                    let next = attempts + 1;
                    shared.errors.fetch_add(1, Ordering::Relaxed);
                    if next < MAX_CHUNK_ATTEMPTS {
                        // 失败块重新入队，而不是丢弃。
                        shared.pending.lock().await.push_back(WorkItem {
                            chunk,
                            attempts: next,
                        });
                        shared.notify.notify_one();
                        tokio::time::sleep(RETRY_DELAY).await;
                    } else {
                        let mut failure = shared.failure.lock().await;
                        if failure.is_none() {
                            *failure = Some(e.to_string());
                        }
                        drop(failure);
                        shared.stop.store(true, Ordering::Relaxed);
                        shared.notify.notify_waiters();
                        break;
                    }
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// 期望：某块持续失败时，把 worker 里的具体原因带出来，
    /// 而不是泛化的「存在未能完成的下载块」。
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn failure_reason_is_propagated() {
        let task = Arc::new(Mutex::new(Task::new(
            "t".to_string(),
            "http://example.invalid/file.bin".to_string(),
            PathBuf::from("unused.bin"),
            8,
        )));

        let res = tokio::time::timeout(
            Duration::from_secs(10),
            run(task, 1, 4, |_task, _chunk, _path| async {
                Err::<(), anyhow::Error>(anyhow::anyhow!("触发了服务器限流或防盗链"))
            }),
        )
        .await
        .expect("调度器不应挂起");

        let err = res.expect_err("持续失败应返回错误").to_string();
        assert!(err.contains("限流"), "应带出具体失败原因，实际: {}", err);
    }
}
