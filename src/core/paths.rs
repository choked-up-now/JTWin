// Copyright (C) 2026 choked-up-now
// SPDX-License-Identifier: AGPL-3.0-only
use std::path::PathBuf;
use std::process::Command;

pub fn get_config_dir() -> PathBuf {
    let mut path = std::env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::current_dir().unwrap());
    path.push("JiTuan");
    if !path.exists() {
        let _ = std::fs::create_dir_all(&path);
    }
    path
}

pub fn get_download_dir() -> PathBuf {
    if let Ok(user_profile) = std::env::var("USERPROFILE") {
        let mut p = PathBuf::from(user_profile);
        p.push("Downloads");
        if p.exists() {
            return p;
        }
    }
    std::env::current_dir().unwrap()
}

/// 原生打开文件夹或文件
pub fn open_in_system(path: &str) -> std::io::Result<()> {
    #[cfg(target_os = "windows")]
    {
        // 使用 cmd /C start 调用系统默认关联程序
        // 注意：start 命令的第一个参数是窗口标题，传空字符串 "" 可以防止带空格的路径被错误解析
        Command::new("cmd")
            .args(["/C", "start", "", path])
            .spawn()?;
    }
    #[cfg(not(target_os = "windows"))]
    {
        Command::new("xdg-open").arg(path).spawn()?;
    }
    Ok(())
}