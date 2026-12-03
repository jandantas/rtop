#[derive(Debug, Clone)]
pub struct MemoryData {
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub available_bytes: u64,
    pub cached_bytes: u64,
    pub buffers_bytes: u64,
    pub swap_total_bytes: u64,
    pub swap_used_bytes: u64,
    pub speed_mts: Option<u32>,
    pub mem_type: Option<String>,
    pub usage_percent: f64,
    pub history: Vec<f64>,
}

impl Default for MemoryData {
    fn default() -> Self {
        Self {
            total_bytes: 1,
            used_bytes: 0,
            available_bytes: 0,
            cached_bytes: 0,
            buffers_bytes: 0,
            swap_total_bytes: 0,
            swap_used_bytes: 0,
            speed_mts: None,
            mem_type: None,
            usage_percent: 0.0,
            history: vec![0.0; 60],
        }
    }
}
