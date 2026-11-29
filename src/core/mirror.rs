// Copyright (C) 2026 choked-up-now
// SPDX-License-Identifier: AGPL-3.0-only

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use crate::core::sys;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct MirrorConfig {
    pub name: String,
    pub target: String,
    pub mirrors: Vec<String>,
}

pub fn get_config_path() -> PathBuf {
    sys::get_config_dir().join("mirrors.json")
}

pub fn use_internal_editor() -> bool {
    let path = sys::get_config_dir().join("use_internal_editor.flag");
    path.exists()
}

pub fn get_mirrors_raw() -> String {
    let path = get_config_path();
    if path.exists() {
        fs::read_to_string(&path).unwrap_or_default()
    } else {
        let default_rules = include_str!("../../mirrors.json");
        let _ = fs::write(&path, default_rules);
        default_rules.to_string()
    }
}

pub fn get_mirrors() -> Vec<MirrorConfig> {
    let content = get_mirrors_raw();
    serde_json::from_str::<Vec<MirrorConfig>>(&content).unwrap_or_default()
}

pub fn save_mirrors(content: &str) -> Result<(), std::io::Error> {
    let path = get_config_path();
    fs::write(path, content)
}

#[cfg(feature = "http")]
fn match_wildcard(url: &str, pattern: &str) -> Option<String> {
    if let Some(star_idx) = pattern.find('*') {
        let prefix = &pattern[..star_idx];
        let suffix = &pattern[star_idx + 1..];
        
        if url.starts_with(prefix) && url.ends_with(suffix) {
            let start = prefix.len();
            let end = url.len() - suffix.len();
            if start <= end {
                return Some(url[start..end].to_string());
            }
        }
        None
    } else {
        if url == pattern {
            Some("".to_string())
        } else {
            None
        }
    }
}

#[cfg(feature = "http")]
pub async fn get_fastest_mirror(url: &str) -> String {
    let rules = get_mirrors();
    let mut candidates = vec![url.to_string()];

    for rule in rules {
        if let Some(dynamic_part) = match_wildcard(url, &rule.target) {
            for m in &rule.mirrors {
                let mirror_url = m.replace("*", &dynamic_part);
                if !candidates.contains(&mirror_url) {
                    candidates.push(mirror_url);
                }
            }
            break;
        }
    }

    if candidates.len() == 1 {
        return candidates[0].clone();
    }

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(3))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
        .build()
        .unwrap_or_default();

    let mut handles = Vec::new();
    for cand in &candidates {
        let client = client.clone();
        let cand = cand.clone();
        handles.push(tokio::spawn(async move {
            let start = std::time::Instant::now();
            let _ = client.head(&cand).send().await;
            (cand, start.elapsed())
        }));
    }

    for handle in handles {
        if let Ok((cand, _duration)) = handle.await {
            return cand;
        }
    }

    candidates[0].clone()
}