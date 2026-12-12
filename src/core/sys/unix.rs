// Copyright (C) 2026 choked-up-now
// SPDX-License-Identifier: AGPL-3.0-only

use std::io::Write;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

// 全局静态变量，用于保存防休眠的子进程句柄
static SLEEP_CHILD: Mutex<Option<Child>> = Mutex::new(None);

pub fn get_config_dir() -> PathBuf {
    let mut path = std::env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            let mut home = PathBuf::from(std::env::var("HOME").unwrap_or_default());
            home.push(".config");
            home
        });
    path.push("jituan");
    if !path.exists() {
        let _ = std::fs::create_dir_all(&path);
    }
    path
}

pub fn get_download_dir() -> PathBuf {
    if let Ok(home) = std::env::var("HOME") {
        let mut p = PathBuf::from(home);
        p.push("Downloads");
        if p.exists() {
            return p;
        }
    }
    std::env::current_dir().unwrap()
}

pub fn open_in_system(path: &str) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        Command::new("open").arg(path).spawn()?;
    }
    #[cfg(target_os = "linux")]
    {
        Command::new("xdg-open").arg(path).spawn()?;
    }
    Ok(())
}

pub fn prevent_sleep(enable: bool) {
    let mut guard = SLEEP_CHILD.lock().unwrap();
    if enable {
        if guard.is_none() {
            // 在 Linux 上使用 systemd-inhibit 阻止休眠，在 macOS 上使用 caffeinate
            #[cfg(target_os = "macos")]
            let child = Command::new("caffeinate")
                .arg("-i")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .ok();

            #[cfg(target_os = "linux")]
            let child = Command::new("systemd-inhibit")
                .args([
                    "--what=idle:sleep",
                    "--who=JiTuan",
                    "--why=Downloading",
                    "sleep",
                    "infinity",
                ])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .ok();

            *guard = child;
        }
    } else {
        if let Some(mut child) = guard.take() {
            let _ = child.kill();
        }
    }
}

pub fn get_free_space(path: &std::path::Path) -> Option<u64> {
    // 使用 POSIX 标准的 statvfs 系统调用获取磁盘剩余空间
    use std::ffi::CString;
    let c_path = CString::new(path.to_string_lossy().as_bytes()).ok()?;
    unsafe {
        let mut stat: libc::statvfs = std::mem::zeroed();
        if libc::statvfs(c_path.as_ptr(), &mut stat) == 0 {
            // f_bavail（可用块数） * f_frsize（块大小）
            Some(stat.f_bavail as u64 * stat.f_frsize as u64)
        } else {
            None
        }
    }
}

pub fn compute_hash(path: &str, algo: &str) -> Result<String, String> {
    let cmd = match algo {
        "MD5" => "md5sum",
        "SHA1" => "sha1sum",
        "SHA256" => "sha256sum",
        "SHA512" => "sha512sum",
        _ => "sha256sum",
    };
    let output = Command::new(cmd)
        .arg(path)
        .output()
        .map_err(|e| e.to_string())?;
    if output.status.success() {
        let stdout_str = String::from_utf8_lossy(&output.stdout);
        let hash = stdout_str
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_lowercase();
        Ok(hash)
    } else {
        Err(format!("{} 调用失败", cmd))
    }
}

pub fn write_log(level: &str, msg: &str) {
    let mut log_path = get_config_dir();
    log_path.push("jituan.log");

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path)
    {
        let _ = writeln!(file, "[{}] [{}] {}", now, level, msg);
    }
}
