#[derive(Debug, Clone)]
pub struct DiskDevice {
    pub name: String,
    pub model: String,
    pub disk_type: String,
    pub total_bytes: u64,
    pub mount_points: Vec<String>,
    pub read_bytes_per_sec: f64,
    pub write_bytes_per_sec: f64,
    pub active_time_percent: f64,
    pub read_history: Vec<f64>,
    pub write_history: Vec<f64>,
    pub active_history: Vec<f64>,
}

impl Default for DiskDevice {
    fn default() -> Self {
        Self {
            name: String::new(),
            model: "Disk".to_string(),
            disk_type: "SSD".to_string(),
            total_bytes: 0,
            mount_points: Vec::new(),
            read_bytes_per_sec: 0.0,
            write_bytes_per_sec: 0.0,
            active_time_percent: 0.0,
            read_history: vec![0.0; 60],
            write_history: vec![0.0; 60],
            active_history: vec![0.0; 60],
        }
    }
}
