#[derive(Debug, Clone)]
pub struct ProcessInfo {
    pub pid: u32,
    pub ppid: u32,
    pub name: String,
    pub cmdline: String,
    pub exe_path: String,
    pub user: String,
    pub status: String,
    pub cpu_percent: f64,
    pub memory_rss_bytes: u64,
    pub disk_read_bytes_per_sec: f64,
    pub disk_write_bytes_per_sec: f64,
    pub threads: u32,
    pub is_app: bool,
    pub app_group: String,
}

impl Default for ProcessInfo {
    fn default() -> Self {
        Self {
            pid: 0,
            ppid: 0,
            name: String::new(),
            cmdline: String::new(),
            exe_path: String::new(),
            user: "unknown".to_string(),
            status: "Sleeping".to_string(),
            cpu_percent: 0.0,
            memory_rss_bytes: 0,
            disk_read_bytes_per_sec: 0.0,
            disk_write_bytes_per_sec: 0.0,
            threads: 1,
            is_app: false,
            app_group: String::new(),
        }
    }
}
