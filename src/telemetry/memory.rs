use std::fs;
use crate::models::MemoryData;
use crate::telemetry::{push_history, read_file_into};

pub struct MemoryCollector {
    history: Vec<f64>,
    speed_mts: Option<u32>,
    mem_type: Option<String>,
    meminfo_buf: String,
}

impl MemoryCollector {
    pub fn new() -> Self {
        let (speed, mtype) = Self::detect_dmi_memory_info();
        Self {
            history: vec![0.0; 60],
            speed_mts: speed,
            mem_type: mtype,
            meminfo_buf: String::with_capacity(2048),
        }
    }

    pub fn collect(&mut self) -> MemoryData {
        let mut total_kb = 0u64;
        let mut free_kb = 0u64;
        let mut avail_kb: Option<u64> = None;
        let mut buffers_kb = 0u64;
        let mut cached_kb = 0u64;
        let mut sreclaimable_kb = 0u64;
        let mut shmem_kb = 0u64;
        let mut swap_total_kb = 0u64;
        let mut swap_free_kb = 0u64;

        if read_file_into("/proc/meminfo", &mut self.meminfo_buf) {
            for line in self.meminfo_buf.lines() {
                let mut parts = line.split_whitespace();
                let Some(key) = parts.next() else { continue };
                let Some(val_str) = parts.next() else { continue };
                let Ok(val) = val_str.parse::<u64>() else { continue };

                match key {
                    "MemTotal:" => total_kb = val,
                    "MemFree:" => free_kb = val,
                    "MemAvailable:" => avail_kb = Some(val),
                    "Buffers:" => buffers_kb = val,
                    "Cached:" => cached_kb = val,
                    "SReclaimable:" => sreclaimable_kb = val,
                    "Shmem:" => shmem_kb = val,
                    "SwapTotal:" => swap_total_kb = val,
                    "SwapFree:" => swap_free_kb = val,
                    _ => {}
                }
            }
        }

        let total_bytes = total_kb.saturating_mul(1024);
        let available_bytes = match avail_kb {
            Some(akb) => akb.saturating_mul(1024),
            None => free_kb
                .saturating_add(cached_kb)
                .saturating_add(buffers_kb)
                .saturating_mul(1024),
        };

        let used_bytes = total_bytes.saturating_sub(available_bytes);
        let cached_bytes = cached_kb
            .saturating_add(sreclaimable_kb)
            .saturating_sub(shmem_kb)
            .saturating_mul(1024);
        let buffers_bytes = buffers_kb.saturating_mul(1024);

        let swap_total_bytes = swap_total_kb.saturating_mul(1024);
        let swap_used_bytes = swap_total_kb
            .saturating_sub(swap_free_kb)
            .saturating_mul(1024);

        let usage_percent = if total_bytes > 0 {
            let pct = (used_bytes as f64 / total_bytes as f64) * 100.0;
            if pct.is_finite() { pct.clamp(0.0, 100.0) } else { 0.0 }
        } else {
            0.0
        };

        push_history(&mut self.history, usage_percent);

        MemoryData {
            total_bytes,
            used_bytes,
            available_bytes,
            cached_bytes,
            buffers_bytes,
            swap_total_bytes,
            swap_used_bytes,
            speed_mts: self.speed_mts,
            mem_type: self.mem_type.clone(),
            usage_percent,
            history: self.history.clone(),
        }
    }

    fn detect_dmi_memory_info() -> (Option<u32>, Option<String>) {
        // Tenta detectar o tipo de memória via EDAC sysfs
        let edac_path = std::path::Path::new("/sys/devices/system/edac/mc");
        if let Ok(entries) = fs::read_dir(edac_path) {
            for entry in entries.flatten() {
                let p = entry.path();
                if let Ok(dimm_entries) = fs::read_dir(&p) {
                    for d_entry in dimm_entries.flatten() {
                        let dp = d_entry.path();
                        if let Ok(mtype) = fs::read_to_string(dp.join("dimm_mem_type")) {
                            let clean = mtype.trim().to_string();
                            if !clean.is_empty() && clean != "Unspecified" && clean != "Unknown" {
                                return (None, Some(clean));
                            }
                        }
                    }
                }
            }
        }

        (None, None)
    }
}
