// Copyright (C) 2026 choked-up-now
// SPDX-License-Identifier: AGPL-3.0-only
use std::sync::Once;

static INIT: Once = Once::new();

pub fn init_crypto() {
    INIT.call_once(|| {
        rustls::crypto::ring::default_provider()
            .install_default()
            .expect("Failed to install ring crypto provider");
    });
}
use anyhow::Result;
use semver::Version;
use serde::Deserialize;
use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Deserialize, Debug)]
struct AtomGitRelease {
    tag_name: String,
    assets: Vec<AtomGitAsset>,
}

#[derive(Deserialize, Debug)]
struct AtomGitAsset {
    name: String,
    browser_download_url: String,
}

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
const UPDATE_API_URL: &str = "https://api.atomgit.com/api/v5/repos/choked-up-now/JTWin/releases";

pub async fn check_update(allow_alpha: bool) -> Result<Option<(String, String)>> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()?;
        
    let resp = client.get(UPDATE_API_URL)
        .header("User-Agent", "JiTuan-Updater")
        .header("Accept", "application/json")
        .send().await?;

    if !resp.status().is_success() {
        return Ok(None);
    }

    let text = resp.text().await?;
    let releases: Vec<AtomGitRelease> = serde_json::from_str(&text)?;
    
    let current_ver = Version::parse(CURRENT_VERSION)?;
    let mut best_ver = current_ver.clone();
    let mut best_download = None;

    for release in releases {
        let tag_str = release.tag_name.trim_start_matches('v');
        if let Ok(ver) = Version::parse(tag_str) {
            if !allow_alpha && !ver.pre.is_empty() {
                continue;
            }

            if ver > best_ver {
                for asset in &release.assets {
                    if asset.name.ends_with(".exe") {
                        best_ver = ver.clone();
                        best_download = Some((tag_str.to_string(), asset.browser_download_url.clone()));
                        break;
                    }
                }
            }
        }
    }
    
    Ok(best_download)
}

pub async fn download_and_install(url: &str) -> Result<()> {
    let client = reqwest::Client::new();
    let res = client.get(url).send().await?;
    let bytes = res.bytes().await?;
    
    // 原生生成唯一的临时文件路径
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    
    let temp_path = std::env::temp_dir().join(format!("JiTuan_Update_{}.exe", timestamp));
    
    {
        let mut temp = std::fs::File::create(&temp_path)?;
        temp.write_all(&bytes)?;
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = std::process::Command::new(&temp_path);
        
        cmd.arg("/S");
        cmd.stdout(std::process::Stdio::null());
        cmd.stderr(std::process::Stdio::null());
        cmd.stdin(std::process::Stdio::null());

        cmd.creation_flags(0x08000000 | 0x00000008); 
        let _ = cmd.spawn();
    }

    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
    std::process::exit(0);
}