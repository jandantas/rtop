#[derive(Debug, Clone)]
pub struct GpuDevice {
    pub id: String,
    pub name: String,
    pub driver: String,
    pub usage_percent: f64,
    pub vram_total_bytes: u64,
    pub vram_used_bytes: u64,
    pub temp_c: Option<f64>,
    pub power_w: Option<f64>,
    pub core_clock_mhz: Option<u32>,
    pub mem_clock_mhz: Option<u32>,
    pub usage_history: Vec<f64>,
    pub vram_history: Vec<f64>,
    pub temp_history: Vec<f64>,
    pub power_history: Vec<f64>,
}

impl Default for GpuDevice {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: "Graphics Processor".to_string(),
            driver: "Unknown".to_string(),
            usage_percent: 0.0,
            vram_total_bytes: 0,
            vram_used_bytes: 0,
            temp_c: None,
            power_w: None,
            core_clock_mhz: None,
            mem_clock_mhz: None,
            usage_history: vec![0.0; 60],
            vram_history: vec![0.0; 60],
            temp_history: vec![0.0; 60],
            power_history: vec![0.0; 60],
        }
    }
}
