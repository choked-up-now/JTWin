// Copyright (C) 2026 choked-up-now
// SPDX-License-Identifier: AGPL-3.0-only

pub mod protocol;
pub mod client;

// 只有在编译这些插件或 CLI 时，才引入 clap 相关的通用入口
#[cfg(any(feature = "http", feature = "p2p", feature = "ftp", feature = "cli", feature = "hash"))]
pub mod plugin;