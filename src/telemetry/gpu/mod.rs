pub mod drm;
pub mod nvidia;

use std::collections::HashMap;
use crate::models::GpuDevice;
use crate::telemetry::push_history;
use drm::DrmCollector;
use nvidia::NvidiaCollector;

pub struct GpuCollector {
    nvidia: Option<NvidiaCollector>,
    drm: DrmCollector,
    histories: HashMap<String, (Vec<f64>, Vec<f64>, Vec<f64>, Vec<f64>)>, // (usage, vram, temp, power)
}

impl GpuCollector {
    pub fn new() -> Self {
        let nvidia = NvidiaCollector::try_new();
        Self {
            nvidia,
            drm: DrmCollector::new(),
            histories: HashMap::new(),
        }
    }

    pub fn collect(&mut self) -> Vec<GpuDevice> {
        let mut devices = Vec::new();

        // 1. Coleta GPUs NVIDIA via NVML
        let has_nvidia = if let Some(ref nv) = self.nvidia {
            let nv_devs = nv.collect();
            let has = !nv_devs.is_empty();
            devices.extend(nv_devs);
            has
        } else {
            false
        };

        // 2. Coleta GPUs Intel e AMD via DRM (pula nvidia se NVML já coletou)
        devices.extend(self.drm.collect(has_nvidia));

        // Se nenhuma GPU for detectada, cria uma representação de fallback leve
        if devices.is_empty() {
            devices.push(GpuDevice {
                id: "generic-0".to_string(),
                name: "Integrated Display Controller".to_string(),
                driver: "Generic Kernel DRM".to_string(),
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
            });
        }

        // Atualiza históricos para cada GPU de forma segura contra pânico
        for gpu in devices.iter_mut() {
            let hist = self.histories.entry(gpu.id.clone()).or_insert_with(|| {
                (vec![0.0; 60], vec![0.0; 60], vec![0.0; 60], vec![0.0; 60])
            });

            push_history(&mut hist.0, gpu.usage_percent);

            let vram_pct = if gpu.vram_total_bytes > 0 {
                let pct = (gpu.vram_used_bytes as f64 / gpu.vram_total_bytes as f64) * 100.0;
                if pct.is_finite() { pct.clamp(0.0, 100.0) } else { 0.0 }
            } else {
                0.0
            };
            push_history(&mut hist.1, vram_pct);
            push_history(&mut hist.2, gpu.temp_c.unwrap_or(0.0));
            push_history(&mut hist.3, gpu.power_w.unwrap_or(0.0));

            gpu.usage_history = hist.0.clone();
            gpu.vram_history = hist.1.clone();
            gpu.temp_history = hist.2.clone();
            gpu.power_history = hist.3.clone();
        }

        self.histories
            .retain(|id, _| devices.iter().any(|g| &g.id == id));

        devices
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_gpu_collector_basic() {
        let mut collector = GpuCollector::new();
        let gpus = collector.collect();
        assert!(!gpus.is_empty(), "GpuCollector deve sempre retornar ao menos uma GPU ou fallback");

        for gpu in &gpus {
            assert!(!gpu.id.is_empty());
            assert!(!gpu.name.is_empty());
            assert_eq!(gpu.usage_history.len(), 60);
            assert_eq!(gpu.vram_history.len(), 60);
        }
    }
}
