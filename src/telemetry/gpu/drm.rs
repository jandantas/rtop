use std::fs;
use std::path::{Path, PathBuf};
use crate::models::GpuDevice;
use crate::telemetry::read_file_into;

pub struct DrmCollector {
    buf: String,
}

impl DrmCollector {
    pub fn new() -> Self {
        Self {
            buf: String::with_capacity(512),
        }
    }

    pub fn collect(&mut self, skip_nvidia: bool) -> Vec<GpuDevice> {
        let mut devices = Vec::new();
        let drm_path = Path::new("/sys/class/drm");
        let Ok(entries) = fs::read_dir(drm_path) else {
            return devices;
        };

        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            // Apenas card<digitos> (ignora conectores card0-HDMI-A-1 e renderD128)
            if !Self::is_drm_card_name(&name) {
                continue;
            }

            let card_path = entry.path();
            let dev_path = card_path.join("device");
            if !dev_path.exists() {
                continue;
            }

            let mut driver = "Unknown DRM".to_string();
            let mut pci_id = String::new();

            if read_file_into(dev_path.join("uevent"), &mut self.buf) {
                for line in self.buf.lines() {
                    if let Some(d) = line.strip_prefix("DRIVER=") {
                        driver = d.trim().to_string();
                    } else if let Some(p) = line.strip_prefix("PCI_ID=") {
                        pci_id = p.trim().to_string();
                    }
                }
            }

            // Fallback para ler o nome do driver via link simbólico caso uevent não tenha DRIVER=
            if driver == "Unknown DRM" {
                if let Ok(driver_link) = fs::read_link(dev_path.join("driver")) {
                    if let Some(drv_name) = driver_link.file_name().and_then(|f| f.to_str()) {
                        driver = drv_name.to_string();
                    }
                }
            }

            let is_nvidia = driver.to_lowercase().contains("nvidia");

            // Se NVML está coletando NVIDIA com sucesso, pula DRM para evitar duplicata
            if is_nvidia && skip_nvidia {
                continue;
            }

            let mut gpu_name = format!("GPU ({})", driver);
            let mut usage_percent = 0.0;
            let mut vram_total = 0u64;
            let mut vram_used = 0u64;
            let mut core_clock_mhz = None;
            let mut mem_clock_mhz = None;
            let mut temp_c = None;
            let mut power_w = None;

            if driver == "amdgpu" {
                gpu_name = "AMD Radeon Graphics".to_string();

                if read_file_into(dev_path.join("gpu_busy_percent"), &mut self.buf)
                    || read_file_into(card_path.join("gpu_busy_percent"), &mut self.buf)
                {
                    if let Ok(busy) = self.buf.trim().parse::<f64>() {
                        if busy.is_finite() {
                            usage_percent = busy.clamp(0.0, 100.0);
                        }
                    }
                }

                if read_file_into(dev_path.join("mem_info_vram_used"), &mut self.buf) {
                    vram_used = self.buf.trim().parse::<u64>().unwrap_or(0);
                }
                if read_file_into(dev_path.join("mem_info_vram_total"), &mut self.buf) {
                    vram_total = self.buf.trim().parse::<u64>().unwrap_or(0);
                }

                // Tenta relógio de GPU AMD (current_gfxclk ou pp_dpm_sclk)
                if read_file_into(dev_path.join("current_gfxclk"), &mut self.buf) {
                    core_clock_mhz = Self::parse_mhz_str(&self.buf);
                }
                if core_clock_mhz.is_none()
                    && read_file_into(dev_path.join("pp_dpm_sclk"), &mut self.buf)
                {
                    core_clock_mhz = Self::parse_active_dpm_clock(&self.buf);
                }
                if read_file_into(dev_path.join("pp_dpm_mclk"), &mut self.buf) {
                    mem_clock_mhz = Self::parse_active_dpm_clock(&self.buf);
                }
            } else if driver == "i915" || driver == "xe" {
                gpu_name = if driver == "xe" {
                    "Intel Arc / Xe Graphics".to_string()
                } else {
                    "Intel HD/UHD/Iris Graphics".to_string()
                };

                let (act_freq, min_freq, max_freq) = if driver == "xe" {
                    let act = self.read_first_u32(&[
                        dev_path.join("tile0/gt0/freq0/act_freq"),
                        dev_path.join("tile0/gt0/freq0/cur_freq"),
                        card_path.join("tile0/gt0/freq0/act_freq"),
                        card_path.join("tile0/gt0/freq0/cur_freq"),
                    ]);
                    let min = self.read_first_u32(&[
                        dev_path.join("tile0/gt0/freq0/min_freq"),
                        dev_path.join("tile0/gt0/freq0/rpn_freq"),
                        card_path.join("tile0/gt0/freq0/min_freq"),
                        card_path.join("tile0/gt0/freq0/rpn_freq"),
                    ]);
                    let max = self.read_first_u32(&[
                        dev_path.join("tile0/gt0/freq0/max_freq"),
                        dev_path.join("tile0/gt0/freq0/rp0_freq"),
                        card_path.join("tile0/gt0/freq0/max_freq"),
                        card_path.join("tile0/gt0/freq0/rp0_freq"),
                    ]);
                    (act, min, max)
                } else {
                    let act = self.read_first_u32(&[
                        card_path.join("gt_act_freq_mhz"),
                        card_path.join("gt/gt0/rps_act_freq_mhz"),
                        dev_path.join(format!("drm/{}/gt_act_freq_mhz", name)),
                        dev_path.join("gt_act_freq_mhz"),
                    ]);
                    let min = self.read_first_u32(&[
                        card_path.join("gt_min_freq_mhz"),
                        card_path.join("gt/gt0/rps_min_freq_mhz"),
                        card_path.join("gt_RPn_freq_mhz"),
                        card_path.join("gt/gt0/rps_RPn_freq_mhz"),
                        dev_path.join(format!("drm/{}/gt_min_freq_mhz", name)),
                        dev_path.join("gt_min_freq_mhz"),
                    ]);
                    let max = self.read_first_u32(&[
                        card_path.join("gt_max_freq_mhz"),
                        card_path.join("gt/gt0/rps_max_freq_mhz"),
                        card_path.join("gt_RP0_freq_mhz"),
                        card_path.join("gt/gt0/rps_RP0_freq_mhz"),
                        dev_path.join(format!("drm/{}/gt_max_freq_mhz", name)),
                        dev_path.join("gt_max_freq_mhz"),
                    ]);
                    (act, min, max)
                };

                if let Some(act_f) = act_freq {
                    core_clock_mhz = Some(act_f);
                    if act_f == 0 {
                        usage_percent = 0.0;
                    } else if let Some(max_f) = max_freq {
                        let act = act_f as f64;
                        let max = max_f as f64;
                        let min = min_freq.unwrap_or(0) as f64;
                        if max > min {
                            let pct = ((act - min) / (max - min)) * 100.0;
                            usage_percent = if pct.is_finite() {
                                pct.clamp(0.0, 100.0)
                            } else {
                                0.0
                            };
                        } else if max > 0.0 && min_freq.is_none() {
                            let pct = (act / max) * 100.0;
                            usage_percent = if pct.is_finite() {
                                pct.clamp(0.0, 100.0)
                            } else {
                                0.0
                            };
                        } else {
                            usage_percent = 0.0;
                        }
                    }
                }
            } else {
                gpu_name = Self::friendly_gpu_name(&driver);
            }

            // Tenta ler hwmon para temperatura, energia e clocks (caso ainda não preenchidos)
            let hwmon_dir = dev_path.join("hwmon");
            if let Ok(hw_entries) = fs::read_dir(hwmon_dir) {
                for hw_entry in hw_entries.flatten() {
                    let hp = hw_entry.path();
                    if temp_c.is_none()
                        && (read_file_into(hp.join("temp1_input"), &mut self.buf)
                            || read_file_into(hp.join("temp2_input"), &mut self.buf))
                    {
                        if let Ok(milli) = self.buf.trim().parse::<f64>() {
                            let c = milli / 1000.0;
                            if c.is_finite() && (-20.0..=150.0).contains(&c) {
                                temp_c = Some(c);
                            }
                        }
                    }
                    if power_w.is_none()
                        && (read_file_into(hp.join("power1_average"), &mut self.buf)
                            || read_file_into(hp.join("power1_input"), &mut self.buf))
                    {
                        if let Ok(micro) = self.buf.trim().parse::<f64>() {
                            let w = micro / 1_000_000.0;
                            if w.is_finite() && w >= 0.0 {
                                power_w = Some(w);
                            }
                        }
                    }
                    if core_clock_mhz.is_none()
                        && read_file_into(hp.join("freq1_input"), &mut self.buf)
                    {
                        if let Ok(hz) = self.buf.trim().parse::<u64>() {
                            if hz > 0 {
                                core_clock_mhz = Some((hz / 1_000_000) as u32);
                            }
                        }
                    }
                    if mem_clock_mhz.is_none()
                        && read_file_into(hp.join("freq2_input"), &mut self.buf)
                    {
                        if let Ok(hz) = self.buf.trim().parse::<u64>() {
                            if hz > 0 {
                                mem_clock_mhz = Some((hz / 1_000_000) as u32);
                            }
                        }
                    }
                }
            }

            let full_name = if !pci_id.is_empty() {
                format!("{} [{}]", gpu_name, pci_id)
            } else {
                gpu_name
            };

            devices.push(GpuDevice {
                id: format!("drm-{}", name),
                name: full_name,
                driver,
                usage_percent,
                vram_total_bytes: vram_total,
                vram_used_bytes: vram_used,
                temp_c,
                power_w,
                core_clock_mhz,
                mem_clock_mhz,
                usage_history: Vec::new(),
                vram_history: Vec::new(),
                temp_history: Vec::new(),
                power_history: Vec::new(),
            });
        }

        devices.sort_by(|a, b| a.id.cmp(&b.id));
        devices
    }

    fn is_drm_card_name(name: &str) -> bool {
        name.strip_prefix("card")
            .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
    }

    fn read_first_u32(&mut self, paths: &[PathBuf]) -> Option<u32> {
        for path in paths {
            if read_file_into(path, &mut self.buf) {
                if let Ok(val) = self.buf.trim().parse::<u32>() {
                    return Some(val);
                }
            }
        }
        None
    }

    fn parse_mhz_str(s: &str) -> Option<u32> {
        let cleaned = s.trim();
        let stripped = cleaned
            .strip_suffix("MHz")
            .or_else(|| cleaned.strip_suffix("Mhz"))
            .or_else(|| cleaned.strip_suffix("mhz"))
            .unwrap_or(cleaned)
            .trim();
        stripped.parse::<u32>().ok()
    }

    fn friendly_gpu_name(driver: &str) -> String {
        match driver {
            "radeon" => "AMD Radeon Graphics (Legacy)".to_string(),
            "nouveau" => "NVIDIA GeForce (Nouveau DRM)".to_string(),
            "virtio-gpu" => "VirtIO GPU (VM)".to_string(),
            "vmwgfx" => "VMware SVGA II (VM)".to_string(),
            "qxl" => "QXL Paravirtual GPU (VM)".to_string(),
            "bochs" | "bochs-drm" => "QEMU Bochs VGA (VM)".to_string(),
            "cirrus" => "Cirrus Logic Graphics (VM)".to_string(),
            "simpledrm" => "SimpleDRM Framebuffer".to_string(),
            "vboxvideo" => "VirtualBox Graphics (VM)".to_string(),
            "hyperv_drm" => "Microsoft Hyper-V Video (VM)".to_string(),
            "asahi" => "Apple Silicon GPU (Asahi)".to_string(),
            "vc4" | "v3d" => "Raspberry Pi VideoCore GPU".to_string(),
            "panfrost" | "panthor" => "ARM Mali GPU".to_string(),
            "msm" => "Qualcomm Adreno GPU".to_string(),
            "etnaviv" => "Vivante GPU (Etnaviv)".to_string(),
            "lima" => "ARM Mali-400/450 GPU (Lima)".to_string(),
            "tegra" => "NVIDIA Tegra GPU".to_string(),
            _ => format!("GPU ({})", driver),
        }
    }

    /// Extrai o clock ativo (em MHz) de arquivos sysfs `pp_dpm_sclk` / `pp_dpm_mclk` (linha marcada com `*`).
    fn parse_active_dpm_clock(content: &str) -> Option<u32> {
        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.ends_with('*') {
                for token in trimmed.split_whitespace() {
                    if token.to_ascii_lowercase().ends_with("mhz") {
                        if let Some(mhz) = Self::parse_mhz_str(token) {
                            return Some(mhz);
                        }
                    }
                }
            }
        }
        None
    }
}
