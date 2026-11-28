// Copyright (C) 2026 choked-up-now
// SPDX-License-Identifier: AGPL-3.0-only
pub mod manager;

use crate::core::action::ActionManager;
use anyhow::{bail, Result};
use std::path::Path;

pub fn determine_engine(url: &str) -> Option<&'static str> {
    if url.starts_with("magnet:") || url.ends_with(".torrent") {
        Some("p2p")
    } else if url.starts_with("ftp://") || url.starts_with("ftps://") {
        Some("ftp")
    } else {
        None
    }
}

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

/// 手写的原生 Percent-Decoding（仅处理简单的 %XX 编码）
fn percent_decode(input: &str) -> String {
    let mut result = Vec::new();
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Ok(h), Ok(l)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                result.push((h << 4) | l);
                i += 3;
                continue;
            }
        }
        result.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&result).to_string()
}

fn hex_val(b: u8) -> Result<u8, ()> {
    match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        b'A'..=b'F' => Ok(b - b'A' + 10),
        _ => Err(()),
    }
}

pub fn extract_filename_from_url(url: &str) -> Option<String> {
    if url.starts_with("magnet:?") {
        if let Some(dn_part) = url.split('&').find(|s| s.starts_with("dn=")) {
            let name = &dn_part[3..];
            // 使用手写的原生解码代替 percent_encoding 库
            return Some(percent_decode(name));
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