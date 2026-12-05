// Copyright (C) 2026 choked-up-now
// SPDX-License-Identifier: AGPL-3.0-only

pub mod core {
    pub mod models;
    pub mod scheduler;
    pub mod storage;
    pub mod i18n;
    pub mod action;
    pub mod task;
    pub mod settings;
    pub mod ipc;
    pub mod sys;
    pub mod mirror;

    #[cfg(feature = "http-lite")]
    pub mod http_client;

    #[cfg(feature = "http")]
    pub mod engine;

    #[cfg(feature = "http-lite")]
    pub mod engine_lite;

    #[cfg(feature = "gui")]
    pub mod updater;

    #[cfg(feature = "p2p")]
    pub mod torrent;

    pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
}