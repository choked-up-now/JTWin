// Copyright (C) 2026 choked-up-now
// SPDX-License-Identifier: AGPL-3.0-only

use std::path::PathBuf;
use std::process::Command;
use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::UI::Shell::{
    ShellExecuteW, SHGetKnownFolderPath, FOLDERID_Downloads, FOLDERID_RoamingAppData,
    KNOWN_FOLDER_FLAG,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::Foundation::HWND;

fn get_known_folder(folder_id: &windows::core::GUID, sub_dir: Option<&str>) -> PathBuf {
    unsafe {
        // 正确的 KNOWN_FOLDER_FLAG 包装
        let res = SHGetKnownFolderPath(folder_id, KNOWN_FOLDER_FLAG(0), None);
        if let Ok(path_ptr) = res {
            // 提取字符串并释放 COM 内存
            let path_str = path_ptr.to_string().unwrap_or_default();
            CoTaskMemFree(Some(path_ptr.0 as _));
            
            let mut path = PathBuf::from(path_str);
            if let Some(sub) = sub_dir {
                path.push(sub);
                if !path.exists() {
                    let _ = std::fs::create_dir_all(&path);
                }
            }
            return path;
        }
    }
    std::env::current_dir().unwrap()
}

pub fn get_config_dir() -> PathBuf {
    get_known_folder(&FOLDERID_RoamingAppData, Some("JiTuan"))
}

pub fn get_download_dir() -> PathBuf {
    get_known_folder(&FOLDERID_Downloads, None)
}

pub fn open_in_system(path: &str) -> std::io::Result<()> {
    unsafe {
        let operation = HSTRING::from("open");
        let file = HSTRING::from(path);
        let ret = ShellExecuteW(
            HWND(std::ptr::null_mut()), // 正确的空窗口句柄
            &operation,
            &file,
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
        
        // ShellExecuteW 返回值大于 32 表示成功
        if ret.0 as isize > 32 {
            Ok(())
        } else {
            Err(std::io::Error::new(
                std::io::ErrorKind::Other,
                format!("ShellExecuteW 失败，错误码: {}", ret.0 as isize),
            ))
        }
    }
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