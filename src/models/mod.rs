pub mod cpu;
pub mod disk;
pub mod gpu;
pub mod memory;
pub mod network;
pub mod process;
pub mod service;

pub use cpu::CpuData;
pub use disk::DiskDevice;
pub use gpu::GpuDevice;
pub use memory::MemoryData;
pub use network::NetworkDevice;
pub use process::ProcessInfo;
pub use service::ServiceUnit;

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct SystemSnapshot {
    pub timestamp: std::time::Instant,
    pub cpu: CpuData,
    pub memory: MemoryData,
    pub disks: Vec<DiskDevice>,
    pub networks: Vec<NetworkDevice>,
    pub gpus: Vec<GpuDevice>,
    pub processes: Vec<ProcessInfo>,
}

impl Default for SystemSnapshot {
    fn default() -> Self {
        Self {
            timestamp: std::time::Instant::now(),
            cpu: CpuData::default(),
            memory: MemoryData::default(),
            disks: Vec::new(),
            networks: Vec::new(),
            gpus: Vec::new(),
            processes: Vec::new(),
        }
    }
}
