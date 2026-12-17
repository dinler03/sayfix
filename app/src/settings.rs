// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Settings, recent files/tools and the local output history (no file
//! contents, no passwords).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const MAX_HISTORY: usize = 50;
pub const MAX_RECENT: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeChoice {
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub path: PathBuf,
    pub tool: String,
    pub bytes: u64,
    /// Unix seconds.
    pub when: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub turkish: bool,
    pub theme: ThemeChoice,
    pub ui_scale: f32,
    pub recent_files: Vec<PathBuf>,
    pub recent_tools: Vec<String>,
    pub history_enabled: bool,
    pub history: Vec<HistoryEntry>,
    pub last_dir: Option<PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        let turkish = std::env::var("LANG")
            .or_else(|_| std::env::var("LC_ALL"))
            .map(|l| l.to_ascii_lowercase().starts_with("tr"))
            .unwrap_or(false)
            || system_is_turkish();
        Settings {
            turkish,
            theme: ThemeChoice::System,
            ui_scale: 1.0,
            recent_files: Vec::new(),
            recent_tools: Vec::new(),
            history_enabled: true,
            history: Vec::new(),
            last_dir: None,
        }
    }
}

#[cfg(windows)]
fn system_is_turkish() -> bool {
    // LANGID 0x041F = Turkish (Turkey).
    unsafe extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    // SAFETY: plain Win32 call without arguments.
    unsafe { GetUserDefaultUILanguage() & 0x3ff == 0x1f }
}

#[cfg(not(windows))]
fn system_is_turkish() -> bool {
    false
}

pub fn config_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("SAYFIX_CONFIG_DIR") {
        return PathBuf::from(dir);
    }
    let base = dirs::config_dir().unwrap_or_else(std::env::temp_dir);
    base.join(if cfg!(windows) { "Sayfix" } else { "sayfix" })
}

pub fn trusted_certs_dir() -> PathBuf {
    config_dir().join("trusted-certs")
}

impl Settings {
    pub fn load() -> Self {
        let path = config_dir().join("settings.json");
        std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice::<Settings>(&b).ok())
            .map(|mut s| {
                s.history.truncate(MAX_HISTORY);
                s.recent_files.truncate(MAX_RECENT);
                s.recent_tools.truncate(8);
                s.ui_scale = s.ui_scale.clamp(0.7, 2.0);
                s
            })
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let dir = config_dir();
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        if let Ok(json) = serde_json::to_vec_pretty(self) {
            let _ = sayfix_core::output::write_atomic(&dir.join("settings.json"), &json, true, &[]);
        }
    }

    pub fn add_recent_file(&mut self, path: &std::path::Path) {
        self.recent_files.retain(|p| p != path);
        self.recent_files.insert(0, path.to_path_buf());
        self.recent_files.truncate(MAX_RECENT);
        if let Some(dir) = path.parent() {
            self.last_dir = Some(dir.to_path_buf());
        }
    }

    pub fn add_recent_tool(&mut self, id: &str) {
        self.recent_tools.retain(|t| t != id);
        self.recent_tools.insert(0, id.to_string());
        self.recent_tools.truncate(8);
    }

    pub fn add_history(&mut self, path: &std::path::Path, tool: &str, bytes: u64) {
        if !self.history_enabled {
            return;
        }
        let when = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        self.history.retain(|h| h.path != path);
        self.history.insert(
            0,
            HistoryEntry {
                path: path.to_path_buf(),
                tool: tool.to_string(),
                bytes,
                when,
            },
        );
        self.history.truncate(MAX_HISTORY);
    }
}
