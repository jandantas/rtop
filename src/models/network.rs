#[derive(Debug, Clone)]
pub struct NetworkDevice {
    pub name: String,
    pub display_name: String,
    pub is_wireless: bool,
    pub rx_bytes_per_sec: f64,
    pub tx_bytes_per_sec: f64,
    pub link_speed_mbps: Option<u64>,
    pub ipv4: Option<String>,
    pub ipv6: Option<String>,
    pub mac: Option<String>,
    pub rx_history: Vec<f64>,
    pub tx_history: Vec<f64>,
}

impl Default for NetworkDevice {
    fn default() -> Self {
        Self {
            name: String::new(),
            display_name: "Network".to_string(),
            is_wireless: false,
            rx_bytes_per_sec: 0.0,
            tx_bytes_per_sec: 0.0,
            link_speed_mbps: None,
            ipv4: None,
            ipv6: None,
            mac: None,
            rx_history: vec![0.0; 60],
            tx_history: vec![0.0; 60],
        }
    }
}
