use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct ProcessInfo {
    pub pid: u32,
    pub ppid: u32,
    pub name: String,
    pub cmdline: Arc<str>,
    pub exe_path: Arc<str>,
    pub user: Arc<str>,
    pub status: &'static str,
    pub cpu_percent: f64,
    pub memory_rss_bytes: u64,
    pub disk_read_bytes_per_sec: f64,
    pub disk_write_bytes_per_sec: f64,
    pub threads: u32,
    pub is_app: bool,
}

impl Default for ProcessInfo {
    fn default() -> Self {
        Self {
            pid: 0,
            ppid: 0,
            name: String::new(),
            cmdline: Arc::from(""),
            exe_path: Arc::from(""),
            user: Arc::from("unknown"),
            status: "Sleeping",
            cpu_percent: 0.0,
            memory_rss_bytes: 0,
            disk_read_bytes_per_sec: 0.0,
            disk_write_bytes_per_sec: 0.0,
            threads: 1,
            is_app: false,
        }
    }
}
