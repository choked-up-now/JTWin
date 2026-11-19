use std::path::PathBuf;

/// 获取配置文件目录 (%APPDATA%\JiTuan)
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

/// 获取默认下载目录 (%USERPROFILE%\Downloads)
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