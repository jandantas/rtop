use std::cmp::Reverse;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;
use crate::models::CpuData;
use crate::telemetry::{push_history, read_file_into};

#[derive(Default)]
struct CoreStat {
    user: u64,
    nice: u64,
    system: u64,
    idle: u64,
    iowait: u64,
    irq: u64,
    softirq: u64,
    steal: u64,
}

impl CoreStat {
    fn total(&self) -> u64 {
        self.user + self.nice + self.system + self.idle + self.iowait + self.irq + self.softirq + self.steal
    }

    fn active(&self) -> u64 {
        self.total() - self.idle - self.iowait
    }
}

pub struct CpuCollector {
    prev_total_stat: CoreStat,
    prev_core_stats: Vec<CoreStat>,
    cur_core_stats: Vec<CoreStat>,
    prev_time: Instant,
    model_name: String,
    physical_cores: u32,
    logical_cores: u32,
    sockets: u32,
    base_freq_ghz: f64,
    virtualization_enabled: bool,
    l1_cache: String,
    l2_cache: String,
    l3_cache: String,
    history: Vec<f64>,
    core_histories: Vec<Vec<f64>>,
    stat_buf: String,
    scratch_buf: String,
    temp_sensor_path: Option<PathBuf>,
}

impl CpuCollector {
    pub fn new() -> Self {
        let (model, phys, log, sockets, base_freq, virt) = Self::read_static_cpuinfo();
        let (l1, l2, l3) = Self::read_cpu_caches();
        let temp_sensor_path = Self::discover_cpu_temperature_path();

        let mut collector = Self {
            prev_total_stat: CoreStat::default(),
            prev_core_stats: Vec::with_capacity(log as usize),
            cur_core_stats: Vec::with_capacity(log as usize),
            prev_time: Instant::now(),
            model_name: model,
            physical_cores: phys,
            logical_cores: log,
            sockets,
            base_freq_ghz: base_freq,
            virtualization_enabled: virt,
            l1_cache: l1,
            l2_cache: l2,
            l3_cache: l3,
            history: vec![0.0; 60],
            core_histories: vec![vec![0.0; 60]; log as usize],
            stat_buf: String::with_capacity(4096),
            scratch_buf: String::with_capacity(512),
            temp_sensor_path,
        };

        // Coleta inicial para ter o primeiro snapshot
        let total = collector.read_proc_stat();
        collector.prev_total_stat = total;
        std::mem::swap(&mut collector.prev_core_stats, &mut collector.cur_core_stats);
        collector
    }

    pub fn collect(&mut self, total_processes: u32, total_threads: u32) -> CpuData {
        let now = Instant::now();
        let _dt = now.duration_since(self.prev_time).as_secs_f64().max(0.001);
        self.prev_time = now;

        let cur_total = self.read_proc_stat();

        // Cálculo de uso global
        let total_delta = cur_total.total().saturating_sub(self.prev_total_stat.total()) as f64;
        let active_delta = cur_total.active().saturating_sub(self.prev_total_stat.active()) as f64;
        let overall_usage = if total_delta > 0.0 {
            let pct = (active_delta / total_delta) * 100.0;
            if pct.is_finite() { pct.clamp(0.0, 100.0) } else { 0.0 }
        } else {
            0.0
        };
        self.prev_total_stat = cur_total;

        // Histórico global protegido contra pânico
        push_history(&mut self.history, overall_usage);

        // Uso por núcleo
        let num_cores = self.cur_core_stats.len();
        let mut core_usages = Vec::with_capacity(num_cores);
        if self.core_histories.len() != num_cores {
            self.core_histories = vec![vec![0.0; 60]; num_cores];
        }

        for (i, cur_c) in self.cur_core_stats.iter().enumerate() {
            let prev_c = self.prev_core_stats.get(i);
            let usage = if let Some(p) = prev_c {
                let t_delta = cur_c.total().saturating_sub(p.total()) as f64;
                let a_delta = cur_c.active().saturating_sub(p.active()) as f64;
                if t_delta > 0.0 {
                    let pct = (a_delta / t_delta) * 100.0;
                    if pct.is_finite() { pct.clamp(0.0, 100.0) } else { 0.0 }
                } else {
                    0.0
                }
            } else {
                0.0
            };
            core_usages.push(usage);

            if let Some(ch) = self.core_histories.get_mut(i) {
                push_history(ch, usage);
            }
        }
        std::mem::swap(&mut self.prev_core_stats, &mut self.cur_core_stats);

        let current_freq = self.read_current_freq();
        let handles = self.read_file_handles();
        let uptime = self.read_uptime();
        let temp = self.read_cpu_temperature();

        CpuData {
            model_name: self.model_name.clone(),
            overall_usage,
            core_usages,
            current_freq_ghz: current_freq,
            base_freq_ghz: self.base_freq_ghz,
            total_processes,
            total_threads,
            total_handles: handles,
            uptime_seconds: uptime,
            physical_cores: self.physical_cores,
            logical_cores: self.logical_cores,
            sockets: self.sockets,
            virtualization_enabled: self.virtualization_enabled,
            l1_cache: self.l1_cache.clone(),
            l2_cache: self.l2_cache.clone(),
            l3_cache: self.l3_cache.clone(),
            temperature_c: temp,
            history: self.history.clone(),
            core_histories: self.core_histories.clone(),
        }
    }

    fn read_proc_stat(&mut self) -> CoreStat {
        self.cur_core_stats.clear();
        if !read_file_into("/proc/stat", &mut self.stat_buf) {
            return CoreStat::default();
        }

        let mut total = CoreStat::default();

        for line in self.stat_buf.lines() {
            if line.starts_with("cpu ") {
                total = Self::parse_cpu_line(line);
            } else if line.starts_with("cpu") && line.as_bytes().get(3).is_some_and(u8::is_ascii_digit) {
                self.cur_core_stats.push(Self::parse_cpu_line(line));
            }
        }

        total
    }

    fn parse_cpu_line(line: &str) -> CoreStat {
        let mut parts = line.split_whitespace();
        let Some(_) = parts.next() else {
            return CoreStat::default();
        };
        let mut next_opt = || parts.next().and_then(|s| s.parse::<u64>().ok());

        let user = next_opt().unwrap_or(0);
        let nice = next_opt().unwrap_or(0);
        let system = next_opt().unwrap_or(0);
        let Some(idle) = next_opt() else {
            return CoreStat::default();
        };

        CoreStat {
            user,
            nice,
            system,
            idle,
            iowait: next_opt().unwrap_or(0),
            irq: next_opt().unwrap_or(0),
            softirq: next_opt().unwrap_or(0),
            steal: next_opt().unwrap_or(0),
        }
    }

    fn parse_cpu_dir_index(name: &str) -> Option<usize> {
        let rest = name.strip_prefix("cpu")?;
        if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        rest.parse::<usize>().ok()
    }

    fn discover_cpu_dirs() -> Vec<PathBuf> {
        let Ok(entries) = fs::read_dir("/sys/devices/system/cpu") else {
            return Vec::new();
        };

        let mut dirs: Vec<(usize, PathBuf)> = entries
            .flatten()
            .filter_map(|entry| {
                let fname = entry.file_name();
                let idx = Self::parse_cpu_dir_index(&fname.to_string_lossy())?;
                Some((idx, entry.path()))
            })
            .collect();

        dirs.sort_by_key(|(idx, _)| *idx);
        dirs.into_iter().map(|(_, path)| path).collect()
    }

    fn is_cpu_online_static(cpu_dir: &Path) -> bool {
        match fs::read_to_string(cpu_dir.join("online")) {
            Ok(s) => s.trim() != "0",
            Err(_) => true,
        }
    }

    fn is_cpu_online(&mut self, cpu_dir: &Path) -> bool {
        if read_file_into(cpu_dir.join("online"), &mut self.scratch_buf) {
            self.scratch_buf.trim() != "0"
        } else {
            true
        }
    }

    fn read_positive_f64(&mut self, path: &Path) -> Option<f64> {
        if !read_file_into(path, &mut self.scratch_buf) {
            return None;
        }
        let val = self.scratch_buf.trim().parse::<f64>().ok()?;
        if val.is_finite() && val > 0.0 {
            Some(val)
        } else {
            None
        }
    }

    fn read_positive_f64_static(path: &Path) -> Option<f64> {
        let content = fs::read_to_string(path).ok()?;
        let val = content.trim().parse::<f64>().ok()?;
        if val.is_finite() && val > 0.0 {
            Some(val)
        } else {
            None
        }
    }

    fn parse_freq_from_model_name(model_name: &str) -> Option<f64> {
        let (_, after_at) = model_name.rsplit_once('@')?;
        let s = after_at.trim();
        let num_end = s
            .find(|c: char| !c.is_ascii_digit() && c != '.')
            .unwrap_or(s.len());
        if num_end == 0 {
            return None;
        }
        let val = s[..num_end].parse::<f64>().ok()?;
        if !val.is_finite() || val <= 0.0 {
            return None;
        }
        let unit = s[num_end..].trim_start().to_ascii_lowercase();
        if unit.starts_with("ghz") {
            Some(val)
        } else if unit.starts_with("mhz") {
            Some(val / 1000.0)
        } else {
            None
        }
    }

    fn detect_base_freq_ghz(cpu_dirs: &[PathBuf], model_name: &str) -> f64 {
        // 1. Tenta cpufreq/base_frequency (em kHz) do primeiro núcleo online que o expuser
        for cpu_dir in cpu_dirs {
            if !Self::is_cpu_online_static(cpu_dir) {
                continue;
            }
            if let Some(khz) = Self::read_positive_f64_static(&cpu_dir.join("cpufreq/base_frequency")) {
                return khz / 1_000_000.0;
            }
        }

        // 2. Fallback: parseia "@ X.XXGHz" / "@ X.XX GHz" / "@ XXXXMHz" do model_name
        if let Some(ghz) = Self::parse_freq_from_model_name(model_name) {
            return ghz;
        }

        // 3. Fallback: maior cpuinfo_max_freq ou scaling_max_freq encontrado nos núcleos online
        let mut max_khz = 0.0f64;
        for cpu_dir in cpu_dirs {
            if !Self::is_cpu_online_static(cpu_dir) {
                continue;
            }
            let khz = Self::read_positive_f64_static(&cpu_dir.join("cpufreq/cpuinfo_max_freq"))
                .or_else(|| Self::read_positive_f64_static(&cpu_dir.join("cpufreq/scaling_max_freq")));
            if let Some(v) = khz {
                if v > max_khz {
                    max_khz = v;
                }
            }
        }

        if max_khz > 0.0 {
            max_khz / 1_000_000.0
        } else {
            0.0
        }
    }

    fn read_static_cpuinfo() -> (String, u32, u32, u32, f64, bool) {
        let mut model_name: Option<String> = None;
        let mut model_fallback: Option<String> = None;
        let mut hardware_fallback: Option<String> = None;
        let mut uarch_fallback: Option<String> = None;
        let mut logical = 0u32;
        let mut proc_packages: HashSet<u32> = HashSet::new();
        let mut proc_core_keys: HashSet<(u32, u32)> = HashSet::new();
        let mut block_phys_id: Option<u32> = None;
        let mut block_core_id: Option<u32> = None;
        let mut virt = Path::new("/dev/kvm").exists();

        if let Ok(content) = fs::read_to_string("/proc/cpuinfo") {
            for line in content.lines() {
                if line.trim().is_empty() {
                    if let Some(cid) = block_core_id {
                        proc_core_keys.insert((block_phys_id.unwrap_or(0), cid));
                    }
                    block_phys_id = None;
                    block_core_id = None;
                    continue;
                }

                let Some((raw_key, raw_val)) = line.split_once(':') else {
                    continue;
                };
                let key = raw_key.trim();
                let val = raw_val.trim();

                if key.eq_ignore_ascii_case("model name") {
                    if !val.is_empty() && model_name.is_none() {
                        model_name = Some(val.to_string());
                    }
                } else if key.eq_ignore_ascii_case("Model") {
                    if !val.is_empty() && model_fallback.is_none() {
                        model_fallback = Some(val.to_string());
                    }
                } else if key.eq_ignore_ascii_case("Hardware") {
                    if !val.is_empty() && hardware_fallback.is_none() {
                        hardware_fallback = Some(val.to_string());
                    }
                } else if key.eq_ignore_ascii_case("uarch") {
                    if !val.is_empty() && uarch_fallback.is_none() {
                        uarch_fallback = Some(val.to_string());
                    }
                } else if key.eq_ignore_ascii_case("processor") {
                    logical += 1;
                } else if key.eq_ignore_ascii_case("physical id") {
                    if let Ok(pid) = val.parse::<u32>() {
                        proc_packages.insert(pid);
                        block_phys_id = Some(pid);
                    }
                } else if key.eq_ignore_ascii_case("core id") {
                    if let Ok(cid) = val.parse::<u32>() {
                        block_core_id = Some(cid);
                    }
                } else if key.eq_ignore_ascii_case("flags") || key.eq_ignore_ascii_case("Features") {
                    if val
                        .split_whitespace()
                        .any(|flag| matches!(flag, "vmx" | "svm" | "virt" | "hyp"))
                    {
                        virt = true;
                    }
                }
            }

            if let Some(cid) = block_core_id {
                proc_core_keys.insert((block_phys_id.unwrap_or(0), cid));
            }
        }

        let cpu_dirs = Self::discover_cpu_dirs();
        let mut sysfs_packages: HashSet<u32> = HashSet::new();
        let mut sysfs_cores: HashSet<(u32, u32)> = HashSet::new();
        let mut online_cpus = 0u32;

        for cpu_dir in &cpu_dirs {
            if !Self::is_cpu_online_static(cpu_dir) {
                continue;
            }
            online_cpus += 1;

            let pkg_id = fs::read_to_string(cpu_dir.join("topology/physical_package_id"))
                .ok()
                .and_then(|s| s.trim().parse::<i32>().ok())
                .filter(|&id| id >= 0)
                .map(|id| id as u32);

            if let Some(pkg) = pkg_id {
                sysfs_packages.insert(pkg);
            }

            if let Some(core_id) = fs::read_to_string(cpu_dir.join("topology/core_id"))
                .ok()
                .and_then(|s| s.trim().parse::<i32>().ok())
                .filter(|&id| id >= 0)
            {
                sysfs_cores.insert((pkg_id.unwrap_or(0), core_id as u32));
            }
        }

        let logical_cores = if logical > 0 { logical } else { online_cpus }.max(1);

        let sockets = if !sysfs_packages.is_empty() {
            sysfs_packages.len() as u32
        } else if !proc_packages.is_empty() {
            proc_packages.len() as u32
        } else {
            1
        }
        .max(1);

        let physical_cores = if !sysfs_cores.is_empty() {
            sysfs_cores.len() as u32
        } else if !proc_core_keys.is_empty() {
            proc_core_keys.len() as u32
        } else {
            logical_cores
        }
        .max(1);

        let model = model_name
            .or(model_fallback)
            .or(hardware_fallback)
            .or(uarch_fallback)
            .unwrap_or_else(|| "Processor".to_string());

        let base_ghz = Self::detect_base_freq_ghz(&cpu_dirs, &model);

        (model, physical_cores, logical_cores, sockets, base_ghz, virt)
    }

    fn read_cpu_caches() -> (String, String, String) {
        let cpu_dirs = Self::discover_cpu_dirs();
        if cpu_dirs.is_empty() {
            return ("N/A".to_string(), "N/A".to_string(), "N/A".to_string());
        }

        let mut seen: HashSet<(String, String, String)> = HashSet::new();
        let mut l1_bytes = 0u64;
        let mut l2_bytes = 0u64;
        let mut l3_bytes = 0u64;

        for cpu_dir in cpu_dirs {
            if !Self::is_cpu_online_static(&cpu_dir) {
                continue;
            }

            let cache_path = cpu_dir.join("cache");
            let Ok(entries) = fs::read_dir(&cache_path) else {
                continue;
            };

            let fallback_scope = cpu_dir
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();

            for entry in entries.flatten() {
                let p = entry.path();
                let level = fs::read_to_string(p.join("level"))
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                if level.is_empty() {
                    continue;
                }

                let cache_type = fs::read_to_string(p.join("type"))
                    .unwrap_or_default()
                    .trim()
                    .to_string();

                let shared_cpu_list = fs::read_to_string(p.join("shared_cpu_list"))
                    .or_else(|_| fs::read_to_string(p.join("shared_cpu_map")))
                    .unwrap_or_else(|_| fallback_scope.clone())
                    .trim()
                    .to_string();

                let size_str = fs::read_to_string(p.join("size")).unwrap_or_default();
                let bytes = Self::parse_size_str(size_str.trim());
                if bytes == 0 {
                    continue;
                }

                if seen.insert((level.clone(), cache_type, shared_cpu_list)) {
                    match level.as_str() {
                        "1" => l1_bytes = l1_bytes.saturating_add(bytes),
                        "2" => l2_bytes = l2_bytes.saturating_add(bytes),
                        "3" => l3_bytes = l3_bytes.saturating_add(bytes),
                        _ => {}
                    }
                }
            }
        }

        (
            Self::format_cache_size(l1_bytes),
            Self::format_cache_size(l2_bytes),
            Self::format_cache_size(l3_bytes),
        )
    }

    fn parse_size_str(s: &str) -> u64 {
        let s = s.trim();
        if let Some(prefix) = s.strip_suffix(['K', 'k']) {
            prefix.trim().parse::<u64>().unwrap_or(0).saturating_mul(1024)
        } else if let Some(prefix) = s.strip_suffix(['M', 'm']) {
            prefix
                .trim()
                .parse::<u64>()
                .unwrap_or(0)
                .saturating_mul(1024 * 1024)
        } else if let Some(prefix) = s.strip_suffix(['G', 'g']) {
            prefix
                .trim()
                .parse::<u64>()
                .unwrap_or(0)
                .saturating_mul(1024 * 1024 * 1024)
        } else {
            s.parse::<u64>().unwrap_or(0)
        }
    }

    fn format_cache_size(bytes: u64) -> String {
        if bytes == 0 {
            "N/A".to_string()
        } else if bytes >= 1024 * 1024 {
            format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
        } else if bytes >= 1024 {
            format!("{} KB", bytes / 1024)
        } else {
            format!("{} B", bytes)
        }
    }

    fn read_current_freq(&mut self) -> f64 {
        if let Ok(entries) = fs::read_dir("/sys/devices/system/cpu") {
            let mut sum_khz = 0.0f64;
            let mut count = 0u32;

            for entry in entries.flatten() {
                let fname = entry.file_name();
                if Self::parse_cpu_dir_index(&fname.to_string_lossy()).is_none() {
                    continue;
                }

                let cpu_dir = entry.path();
                if !self.is_cpu_online(&cpu_dir) {
                    continue;
                }

                let freq_khz = self
                    .read_positive_f64(&cpu_dir.join("cpufreq/scaling_cur_freq"))
                    .or_else(|| self.read_positive_f64(&cpu_dir.join("cpufreq/cpuinfo_cur_freq")));

                if let Some(khz) = freq_khz {
                    sum_khz += khz;
                    count += 1;
                }
            }

            if count > 0 {
                let avg_ghz = (sum_khz / count as f64) / 1_000_000.0;
                if avg_ghz.is_finite() && avg_ghz > 0.0 {
                    return avg_ghz;
                }
            }
        }

        // Fallback para média de `cpu MHz` em /proc/cpuinfo
        if read_file_into("/proc/cpuinfo", &mut self.scratch_buf) {
            let mut sum_mhz = 0.0f64;
            let mut count = 0u32;
            for line in self.scratch_buf.lines() {
                if let Some((key, val)) = line.split_once(':') {
                    if key.trim().eq_ignore_ascii_case("cpu MHz") {
                        if let Ok(mhz) = val.trim().parse::<f64>() {
                            if mhz.is_finite() && mhz > 0.0 {
                                sum_mhz += mhz;
                                count += 1;
                            }
                        }
                    }
                }
            }
            if count > 0 {
                let avg_ghz = (sum_mhz / count as f64) / 1000.0;
                if avg_ghz.is_finite() && avg_ghz > 0.0 {
                    return avg_ghz;
                }
            }
        }

        0.0
    }

    fn read_file_handles(&mut self) -> u64 {
        if read_file_into("/proc/sys/fs/file-nr", &mut self.scratch_buf) {
            if let Some(first) = self.scratch_buf.split_whitespace().next() {
                return first.parse::<u64>().unwrap_or(0);
            }
        }
        0
    }

    fn read_uptime(&mut self) -> u64 {
        if read_file_into("/proc/uptime", &mut self.scratch_buf) {
            if let Some(first) = self.scratch_buf.split_whitespace().next() {
                if let Ok(secs) = first.parse::<f64>() {
                    if secs.is_finite() && secs >= 0.0 {
                        return secs as u64;
                    }
                }
            }
        }
        0
    }

    fn is_valid_temp_path(path: &Path) -> bool {
        let Ok(content) = fs::read_to_string(path) else {
            return false;
        };
        let Ok(milli) = content.trim().parse::<f64>() else {
            return false;
        };
        let c = milli / 1000.0;
        c.is_finite() && (-20.0..=150.0).contains(&c)
    }

    fn hwmon_driver_rank(name: &str) -> u8 {
        match name {
            "coretemp" | "k10temp" | "zenpower" | "zenpower3" | "zenpower5"
            | "cpu_thermal" | "soc_thermal" | "x86_pkg_temp" | "bcm2835_thermal" => 3,
            n if n.starts_with("zenpower") => 3,
            "thinkpad" | "dell_smm" | "dell_ddv" | "asus-ec-sensors" | "asus_ec_sensors"
            | "nct6775" | "it87" | "acpi" | "acpitz" => 2,
            n if n.starts_with("nct67") || n.starts_with("it87") || n.starts_with("it86") => 2,
            _ => 0,
        }
    }

    /// Descobre o caminho do sensor de temperatura da CPU uma única vez na inicialização.
    fn discover_cpu_temperature_path() -> Option<PathBuf> {
        // 1. Prioriza /sys/class/hwmon/hwmon*
        if let Ok(entries) = fs::read_dir("/sys/class/hwmon") {
            let mut best_hwmon: Option<((u8, u8, Reverse<usize>), PathBuf)> = None;

            for entry in entries.flatten() {
                let hwmon_dir = entry.path();
                let Ok(name) = fs::read_to_string(hwmon_dir.join("name")) else {
                    continue;
                };
                let driver_name = name.trim().to_ascii_lowercase();
                let driver_rank = Self::hwmon_driver_rank(&driver_name);
                if driver_rank == 0 {
                    continue;
                }

                let Ok(files) = fs::read_dir(&hwmon_dir) else {
                    continue;
                };
                for file in files.flatten() {
                    let fname = file.file_name();
                    let fname_str = fname.to_string_lossy();
                    let Some(idx_str) = fname_str
                        .strip_prefix("temp")
                        .and_then(|s| s.strip_suffix("_input"))
                    else {
                        continue;
                    };
                    let Ok(sensor_idx) = idx_str.parse::<usize>() else {
                        continue;
                    };

                    let input_path = file.path();
                    if !Self::is_valid_temp_path(&input_path) {
                        continue;
                    }

                    let label = fs::read_to_string(hwmon_dir.join(format!("temp{}_label", sensor_idx)))
                        .unwrap_or_default()
                        .trim()
                        .to_ascii_lowercase();

                    let label_rank = if label.contains("package id 0")
                        || label.contains("tctl")
                        || label.contains("tdie")
                    {
                        4u8
                    } else if label.contains("cpu") || label.contains("package") {
                        3u8
                    } else if label.is_empty() && sensor_idx == 1 {
                        2u8
                    } else {
                        1u8
                    };

                    let score = (driver_rank, label_rank, Reverse(sensor_idx));
                    if best_hwmon
                        .as_ref()
                        .map_or(true, |(best_score, _)| score > *best_score)
                    {
                        best_hwmon = Some((score, input_path));
                    }
                }
            }

            if let Some((_, path)) = best_hwmon {
                return Some(path);
            }
        }

        // 2. Fallback dinâmico para /sys/class/thermal/thermal_zone*
        if let Ok(entries) = fs::read_dir("/sys/class/thermal") {
            let mut best_zone: Option<((u8, Reverse<usize>), PathBuf)> = None;

            for entry in entries.flatten() {
                let fname = entry.file_name();
                let name_str = fname.to_string_lossy();
                let Some(idx_str) = name_str.strip_prefix("thermal_zone") else {
                    continue;
                };
                let Ok(zone_idx) = idx_str.parse::<usize>() else {
                    continue;
                };

                let zone_dir = entry.path();
                let Ok(zone_type) = fs::read_to_string(zone_dir.join("type")) else {
                    continue;
                };
                let zt = zone_type.trim().to_ascii_lowercase();
                let rank = if zt == "x86_pkg_temp"
                    || zt == "tcpu"
                    || zt == "cpu-thermal"
                    || zt == "cpu_thermal"
                    || zt == "soc-thermal"
                    || zt == "soc_thermal"
                    || zt == "k10temp"
                {
                    2u8
                } else if zt == "acpitz" {
                    1u8
                } else {
                    continue;
                };

                let temp_path = zone_dir.join("temp");
                if !Self::is_valid_temp_path(&temp_path) {
                    continue;
                }

                let score = (rank, Reverse(zone_idx));
                if best_zone
                    .as_ref()
                    .map_or(true, |(best_score, _)| score > *best_score)
                {
                    best_zone = Some((score, temp_path));
                }
            }

            if let Some((_, path)) = best_zone {
                return Some(path);
            }
        }

        None
    }

    fn read_cpu_temperature(&mut self) -> Option<f64> {
        let path = self.temp_sensor_path.as_ref()?;
        if read_file_into(path, &mut self.scratch_buf) {
            if let Ok(milli) = self.scratch_buf.trim().parse::<f64>() {
                let c = milli / 1000.0;
                if c.is_finite() && (-20.0..=150.0).contains(&c) {
                    return Some(c);
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cpu_collector_basic() {
        let mut collector = CpuCollector::new();
        assert!(collector.logical_cores >= 1);
        assert!(collector.physical_cores >= 1);
        assert!(collector.sockets >= 1);
        assert!(!collector.model_name.is_empty());

        let data = collector.collect(100, 500);
        assert_eq!(data.total_processes, 100);
        assert_eq!(data.total_threads, 500);
        assert!(data.sockets >= 1);
        assert!(data.overall_usage.is_finite());
        assert!(data.current_freq_ghz.is_finite());
        assert!(data.base_freq_ghz.is_finite());
        assert_eq!(data.core_usages.len(), collector.logical_cores as usize);
        assert_eq!(data.history.len(), 60);
    }

    #[test]
    fn test_parse_freq_from_model_name() {
        assert_eq!(
            CpuCollector::parse_freq_from_model_name("Intel(R) Core(TM) i7-10700K CPU @ 3.80GHz"),
            Some(3.8)
        );
        assert_eq!(
            CpuCollector::parse_freq_from_model_name("Intel(R) Pentium(R) CPU @ 2.40 GHz"),
            Some(2.4)
        );
        assert_eq!(
            CpuCollector::parse_freq_from_model_name("Generic CPU @ 2400MHz"),
            Some(2.4)
        );
        assert_eq!(
            CpuCollector::parse_freq_from_model_name("12th Gen Intel(R) Core(TM) i5-1235U"),
            None
        );
    }

    #[test]
    fn test_parse_cpu_dir_index() {
        assert_eq!(CpuCollector::parse_cpu_dir_index("cpu0"), Some(0));
        assert_eq!(CpuCollector::parse_cpu_dir_index("cpu12"), Some(12));
        assert_eq!(CpuCollector::parse_cpu_dir_index("cpu"), None);
        assert_eq!(CpuCollector::parse_cpu_dir_index("cpufreq"), None);
        assert_eq!(CpuCollector::parse_cpu_dir_index("cpuidle"), None);
        assert_eq!(CpuCollector::parse_cpu_dir_index("cpu0a"), None);
    }

    #[test]
    fn test_parse_size_str() {
        assert_eq!(CpuCollector::parse_size_str("32K"), 32 * 1024);
        assert_eq!(CpuCollector::parse_size_str("512k"), 512 * 1024);
        assert_eq!(CpuCollector::parse_size_str("16M"), 16 * 1024 * 1024);
        assert_eq!(CpuCollector::parse_size_str("2G"), 2 * 1024 * 1024 * 1024);
        assert_eq!(CpuCollector::parse_size_str("100"), 100);
        assert_eq!(CpuCollector::parse_size_str(""), 0);
    }
}
