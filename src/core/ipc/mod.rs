// Copyright (C) 2026 choked-up-now
// SPDX-License-Identifier: AGPL-3.0-only

pub mod client;
pub mod protocol;

// 只要包含这些插件特性，就引入 clap 相关的通用入口
#[cfg(any(
    feature = "http",
    feature = "http-lite",
    feature = "p2p",
    feature = "ftp",
    feature = "cli",
    feature = "hash"
))]
pub mod plugin;
