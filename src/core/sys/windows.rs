// Copyright (C) 2026 choked-up-now
// SPDX-License-Identifier: AGPL-3.0-only
use std::path::PathBuf;
use std::process::Command;
use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn get_config_dir() -> PathBuf {
    let mut path = std::env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::current_dir().unwrap());
    path.push("JiTuan");
    if !path.exists() { let _ = std::fs::create_dir_all(&path); }
    path
}

pub fn get_download_dir() -> PathBuf {
    if let Ok(user_profile) = std::env::var("USERPROFILE") {
        let mut p = PathBuf::from(user_profile);
        p.push("Downloads");
        if p.exists() { return p; }
    }
    std::env::current_dir().unwrap()
}

pub fn open_in_system(path: &str) -> std::io::Result<()> {
    Command::new("cmd").args(["/C", "start", "", path]).spawn()?;
    Ok(())
}

pub fn compute_hash(path: &str, algo: &str) -> Result<String, String> {
    let output = Command::new("certutil")
        .args(["-hashfile", path, algo])
        .output()
        .map_err(|e| e.to_string())?;
    if output.status.success() {
        let stdout_str = String::from_utf8_lossy(&output.stdout);
        let hash = stdout_str.lines().nth(1).unwrap_or("").replace(" ", "").to_lowercase();
        Ok(hash)
    } else {
        Err("certutil 调用失败".to_string())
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