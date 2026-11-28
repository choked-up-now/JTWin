// Copyright (C) 2026 choked-up-now
// SPDX-License-Identifier: AGPL-3.0-only
pub mod core {
    pub mod engine;
    pub mod models;
    pub mod scheduler;
    pub mod storage;
    pub mod updater;
    pub mod mirror;
    pub mod i18n;
    pub mod action;
    pub mod task;
    pub mod settings;
    pub mod ipc;
    pub mod sys; // 修改这里

    #[cfg(feature = "p2p")]
    pub mod torrent;
}