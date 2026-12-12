// Copyright (C) 2026 choked-up-now
// SPDX-License-Identifier: AGPL-3.0-only
use crate::core::models::Task;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tokio::io::AsyncWriteExt;

/// 进度文件的 schema 版本。升级格式时递增，旧文件缺该字段时按 1 处理。
const META_VERSION: u32 = 1;

/// 落盘信封：版本在外层，任务字段平铺，保持与旧 .jtdl 兼容。
#[derive(Serialize, Deserialize)]
struct MetaFile {
    #[serde(default = "default_version")]
    version: u32,
    #[serde(flatten)]
    task: Task,
}

fn default_version() -> u32 {
    META_VERSION
}

/// 原子覆盖写：写临时文件 -> sync_all -> rename 替换目标。
/// 目标文件在被完整替换前始终保持上一次的成功内容，不会留下半截 JSON。
async fn atomic_write(path: &Path, content: &str) -> Result<()> {
    let tmp = temp_path_for(path); // path 即 meta_path_for 的结果
    // 上次在 rename 之前被杀可能留下临时文件，先清掉再复用。
    let _ = tokio::fs::remove_file(&tmp).await;

    let mut file = tokio::fs::File::create(&tmp)
        .await
        .context("创建临时进度文件失败")?;
    file.write_all(content.as_bytes())
        .await
        .context("写入临时进度文件失败")?;
    file.sync_all().await.context("刷新临时进度文件失败")?;
    drop(file);

    tokio::fs::rename(&tmp, path)
        .await
        .context("提交 .jtdl 文件失败")?;
    Ok(())
}

fn append_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

/// 进度文件路径：保留完整文件名再追加 .jtdl。
/// 不能用 with_extension("jtdl")，否则 a.zip 与 a.tar 会共用 a.jtdl。
pub fn meta_path_for(file_path: &Path) -> PathBuf {
    append_suffix(file_path, ".jtdl")
}

fn temp_path_for(meta_path: &Path) -> PathBuf {
    append_suffix(meta_path, ".tmp")
}

pub async fn save_task(task: &Task) -> Result<()> {
    let meta_path = meta_path_for(&task.file_path);
    let meta = MetaFile {
        version: META_VERSION,
        task: task.clone(),
    };
    let json = serde_json::to_string_pretty(&meta).context("序列化任务失败")?;
    atomic_write(&meta_path, &json).await
}

pub async fn load_task(meta_path: &Path) -> Result<Task> {
    let json = tokio::fs::read_to_string(meta_path)
        .await
        .context("读取 .jtdl 文件失败")?;
    let meta: MetaFile = serde_json::from_str(&json).context("解析 .jtdl 文件失败")?;
    if meta.version != META_VERSION {
        bail!(
            "不支持的 .jtdl 版本 {}（当前支持版本 {}）",
            meta.version,
            META_VERSION
        );
    }
    Ok(meta.task)
}

#[cfg(test)]
mod tests {
    use super::{load_task, save_task};
    use crate::core::models::Task;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let id = SEQ.fetch_add(1, Ordering::SeqCst);
            let dir = std::env::temp_dir().join(format!(
                "jituan-storage-test-{}-{}",
                std::process::id(),
                id
            ));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn file(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn sample_task(dir: &TempDir, name: &str) -> Task {
        let mut t = Task::new(
            "task-1".to_string(),
            "https://example.com/a.zip".to_string(),
            dir.file(name),
            8 * 1024 * 1024,
        );
        t.downloaded_bytes = 1234;
        t.chunks[0].is_finished = true;
        t
    }

    fn meta_of(t: &Task) -> PathBuf {
        super::meta_path_for(&t.file_path)
    }

    /// 表征测试：锁住现有正确的读写行为，重构期间不许变。
    #[tokio::test]
    async fn roundtrip_preserves_task_fields() {
        let dir = TempDir::new();
        let t = sample_task(&dir, "a.zip");
        save_task(&t).await.unwrap();

        let loaded = load_task(&meta_of(&t)).await.unwrap();
        assert_eq!(loaded.id, "task-1");
        assert_eq!(loaded.total_size, 8 * 1024 * 1024);
        assert_eq!(loaded.downloaded_bytes, 1234);
        assert_eq!(loaded.chunks.len(), 2);
        assert!(loaded.chunks[0].is_finished);
    }

    /// 期望：进度文件带 schema 版本，便于后续升级时识别旧格式。
    #[tokio::test]
    async fn saved_meta_carries_schema_version() {
        let dir = TempDir::new();
        let t = sample_task(&dir, "a.zip");
        save_task(&t).await.unwrap();

        let text = tokio::fs::read_to_string(meta_of(&t)).await.unwrap();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            v.get("version").and_then(|x| x.as_u64()),
            Some(1),
            "进度文件应带 schema 版本"
        );
    }

    /// 期望：遇到未来版本的进度文件时明确报错，而不是按当前格式误读。
    #[tokio::test]
    async fn load_task_rejects_future_schema_version() {
        let dir = TempDir::new();
        let t = sample_task(&dir, "a.zip");
        save_task(&t).await.unwrap();
        let meta = meta_of(&t);

        let text = tokio::fs::read_to_string(&meta).await.unwrap();
        let mut v: serde_json::Value = serde_json::from_str(&text).unwrap();
        v["version"] = serde_json::json!(999);
        tokio::fs::write(&meta, serde_json::to_string_pretty(&v).unwrap())
            .await
            .unwrap();

        let err = load_task(&meta).await.unwrap_err();
        assert!(
            err.to_string().contains("版本"),
            "应报版本不兼容，实际: {}",
            err
        );
    }

    /// 表征测试：损坏的 JSON 必须报错，不能悄悄造出一个空任务。
    #[tokio::test]
    async fn load_task_rejects_corrupt_json() {
        let dir = TempDir::new();
        let meta = dir.file("a.jtdl");
        tokio::fs::write(&meta, "{\"version\": 1, \"id\": ")
            .await
            .unwrap();
        assert!(load_task(&meta).await.is_err());
    }

    /// 回归：模拟上次写到一半被杀留下的半截文件，下一次保存必须能恢复成可用进度。
    #[tokio::test]
    async fn save_task_recovers_from_half_written_meta() {
        let dir = TempDir::new();
        let t = sample_task(&dir, "a.zip");
        let meta = meta_of(&t);
        tokio::fs::write(&meta, "{\"version\": 1, \"chunks\": [")
            .await
            .unwrap();

        save_task(&t).await.unwrap();
        let loaded = load_task(&meta).await.unwrap();
        assert_eq!(loaded.downloaded_bytes, 1234);
    }

    /// 回归：原子写落地后不应在下载目录留下 .tmp 垃圾文件。
    #[tokio::test]
    async fn save_task_leaves_no_temp_file() {
        let dir = TempDir::new();
        let t = sample_task(&dir, "a.zip");
        save_task(&t).await.unwrap();

        let leftovers: Vec<String> = std::fs::read_dir(&dir.0)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "不应残留临时文件: {:?}", leftovers);
    }

    /// 回归：同名不同扩展名不能共用同一个进度文件。
    #[test]
    fn meta_path_for_distinguishes_same_stem_extensions() {
        let a = super::meta_path_for(std::path::Path::new("/downloads/a.zip"));
        let b = super::meta_path_for(std::path::Path::new("/downloads/a.tar"));
        assert_ne!(a, b, "a.zip 与 a.tar 不应共用进度文件");
        assert!(a.to_string_lossy().ends_with("a.zip.jtdl"));
        assert!(b.to_string_lossy().ends_with("a.tar.jtdl"));
    }

    /// 回归：save_task 落盘路径必须与 meta_path_for 一致。
    #[tokio::test]
    async fn save_task_writes_to_meta_path_for() {
        let dir = TempDir::new();
        let t = sample_task(&dir, "a.zip");
        save_task(&t).await.unwrap();

        let expected = super::meta_path_for(&t.file_path);
        assert!(expected.exists());
        assert!(!t.file_path.with_extension("jtdl").exists());
        let loaded = load_task(&expected).await.unwrap();
        assert_eq!(loaded.downloaded_bytes, 1234);
    }
}
