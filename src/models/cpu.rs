#[derive(Debug, Clone)]
pub struct CpuData {
    pub model_name: String,
    pub overall_usage: f64,
    pub core_usages: Vec<f64>,
    pub current_freq_ghz: f64,
    pub base_freq_ghz: f64,
    pub total_processes: u32,
    pub total_threads: u32,
    pub total_handles: u64,
    pub uptime_seconds: u64,
    pub physical_cores: u32,
    pub logical_cores: u32,
    pub sockets: u32,
    pub virtualization_enabled: bool,
    pub l1_cache: String,
    pub l2_cache: String,
    pub l3_cache: String,
    pub temperature_c: Option<f64>,
    pub history: Vec<f64>,
    pub core_histories: Vec<Vec<f64>>,
}

impl Default for CpuData {
    fn default() -> Self {
        Self {
            model_name: "Generic Processor".to_string(),
            overall_usage: 0.0,
            core_usages: Vec::new(),
            current_freq_ghz: 0.0,
            base_freq_ghz: 0.0,
            total_processes: 0,
            total_threads: 0,
            total_handles: 0,
            uptime_seconds: 0,
            physical_cores: 1,
            logical_cores: 1,
            sockets: 1,
            virtualization_enabled: false,
            l1_cache: "N/A".to_string(),
            l2_cache: "N/A".to_string(),
            l3_cache: "N/A".to_string(),
            temperature_c: None,
            history: vec![0.0; 60],
            core_histories: Vec::new(),
        }
    }
}
