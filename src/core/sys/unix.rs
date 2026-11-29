// Copyright (C) 2026 choked-up-now
// SPDX-License-Identifier: AGPL-3.0-only

use std::path::PathBuf;
use std::process::Command;
use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn get_config_dir() -> PathBuf {
    let mut path = std::env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            let mut home = PathBuf::from(std::env::var("HOME").unwrap_or_default());
            home.push(".config");
            home
        });
    path.push("jituan");
    if !path.exists() { let _ = std::fs::create_dir_all(&path); }
    path
}

pub fn get_download_dir() -> PathBuf {
    if let Ok(home) = std::env::var("HOME") {
        let mut p = PathBuf::from(home);
        p.push("Downloads");
        if p.exists() { return p; }
    }
    std::env::current_dir().unwrap()
}

pub fn open_in_system(path: &str) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    { Command::new("open").arg(path).spawn()?; }
    #[cfg(target_os = "linux")]
    { Command::new("xdg-open").arg(path).spawn()?; }
    Ok(())
}

pub fn prevent_sleep(_enable: bool) {
    // Linux 下的防休眠暂留空
}

pub fn get_free_space(_path: &std::path::Path) -> Option<u64> {
    // Linux 下的空间预检暂留空
    None
}

pub fn compute_hash(path: &str, algo: &str) -> Result<String, String> {
    let cmd = match algo {
        "MD5" => "md5sum", "SHA1" => "sha1sum", "SHA256" => "sha256sum", "SHA512" => "sha512sum",
        _ => "sha256sum",
    };
    let output = Command::new(cmd).arg(path).output().map_err(|e| e.to_string())?;
    if output.status.success() {
        let stdout_str = String::from_utf8_lossy(&output.stdout);
        let hash = stdout_str.split_whitespace().next().unwrap_or("").to_lowercase();
        Ok(hash)
    } else {
        Err(format!("{} 调用失败", cmd))
    }
}

pub fn write_log(level: &str, msg: &str) {
    let mut log_path = get_config_dir();
    log_path.push("jituan.log");
    
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(log_path) {
        let _ = writeln!(file, "[{}] [{}] {}", now, level, msg);
    }
}