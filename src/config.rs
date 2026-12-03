use std::fs;
use std::path::PathBuf;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub interval_ms: u64,
    pub cpu_logical_cores: bool,
    pub network_in_bits: bool,
    pub remember_last_tab: bool,
    pub last_tab: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            interval_ms: 1000,
            cpu_logical_cores: false,
            network_in_bits: false,
            remember_last_tab: true,
            last_tab: "performance".to_string(),
        }
    }
}

impl AppConfig {
    pub fn config_path() -> PathBuf {
        let base_dir = std::env::var("XDG_CONFIG_HOME")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                let home = std::env::var("HOME")
                    .ok()
                    .filter(|v| !v.trim().is_empty())
                    .unwrap_or_else(|| ".".to_string());
                PathBuf::from(home).join(".config")
            });
        base_dir.join("rtop").join("config.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(content) = fs::read_to_string(&path) {
            if let Ok(cfg) = serde_json::from_str(&content) {
                return cfg;
            }
        }
        Self::default()
    }

    pub fn save(&self) {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, json);
        }
    }

    pub fn update_last_tab(&mut self, tab: &str) {
        if self.remember_last_tab {
            self.last_tab = tab.to_string();
            self.save();
        }
    }

    pub fn update_interval(&mut self, interval_ms: u64) {
        self.interval_ms = interval_ms;
        self.save();
    }

    pub fn update_network_units(&mut self, in_bits: bool) {
        self.network_in_bits = in_bits;
        self.save();
    }

    pub fn update_remember_last_tab(&mut self, remember: bool) {
        self.remember_last_tab = remember;
        self.save();
    }
}
