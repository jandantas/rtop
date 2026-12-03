#[derive(Debug, Clone)]
pub struct ServiceUnit {
    pub id: String,
    pub description: String,
    pub load_state: String,
    pub active_state: String,
    pub sub_state: String,
    pub main_pid: u32,
}

impl Default for ServiceUnit {
    fn default() -> Self {
        Self {
            id: String::new(),
            description: String::new(),
            load_state: "loaded".to_string(),
            active_state: "inactive".to_string(),
            sub_state: "dead".to_string(),
            main_pid: 0,
        }
    }
}
