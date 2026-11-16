pub mod manager;

use crate::core::action::ActionManager;
use anyhow::{bail, Result};
use std::path::Path;

/// 统一识别链接类型，决定使用哪个引擎
/// 返回 None 代表走内置的 HTTP 引擎，返回 Some("xxx") 代表拉起对应的插件
pub fn determine_engine(url: &str) -> Option<&'static str> {
    if url.starts_with("magnet:") || url.ends_with(".torrent") {
        Some("p2p")
    } else if url.starts_with("ftp://") || url.starts_with("ftps://") {
        Some("ftp")
    } else {
        None
    }
}

/// 统一的下载后动作执行
pub fn handle_post_download(file_path: &Path, auto_action: bool) -> Result<Option<String>> {
    if !file_path.exists() {
        bail!("下载文件不存在，无法执行后续动作");
    }

    if auto_action {
        let manager = ActionManager::new();
        match manager.trigger_action(file_path) {
            Ok(msg) => Ok(msg),
            Err(e) => bail!("动作执行失败: {}", e),
        }
    } else {
        Ok(None)
    }
}

/// 从 URL 中智能提取文件名（统一逻辑）
pub fn extract_filename_from_url(url: &str) -> Option<String> {
    if url.starts_with("magnet:?") {
        if let Some(dn_part) = url.split('&').find(|s| s.starts_with("dn=")) {
            let name = &dn_part[3..];
            return Some(percent_encoding::percent_decode_str(name).decode_utf8_lossy().to_string());
        }
        return None;
    }
    let path = url.split('?').next()?;
    let parts: Vec<&str> = path.split('/').collect();
    let last = parts.last()?;
    if !last.is_empty() && last.contains('.') {
        Some(last.to_string())
    } else {
        None
    }
}