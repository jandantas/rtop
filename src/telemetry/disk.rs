use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::Instant;
use crate::models::DiskDevice;
use crate::telemetry::{push_history, read_file_into};

struct DiskRawStat {
    read_bytes: u64,
    write_bytes: u64,
    io_ticks: u64,
}

#[derive(Clone)]
struct CachedDisk {
    name: String,
    model: String,
    disk_type: String,
    total_bytes: u64,
    mount_points: Vec<String>,
}

pub struct DiskCollector {
    prev_stats: HashMap<String, DiskRawStat>,
    cur_stats: HashMap<String, DiskRawStat>,
    prev_time: Instant,
    disk_histories: HashMap<String, (Vec<f64>, Vec<f64>, Vec<f64>)>, // (read, write, active)
    cached_disks: Vec<CachedDisk>,
    tick_count: u64,
    diskstats_buf: String,
    mounts_buf: String,
    sys_buf: String,
}

impl DiskCollector {
    pub fn new() -> Self {
        let mut collector = Self {
            prev_stats: HashMap::new(),
            cur_stats: HashMap::new(),
            prev_time: Instant::now(),
            disk_histories: HashMap::new(),
            cached_disks: Vec::new(),
            tick_count: 0,
            diskstats_buf: String::with_capacity(4096),
            mounts_buf: String::with_capacity(4096),
            sys_buf: String::with_capacity(256),
        };
        collector.refresh_disks_cache();
        // Amostragem inicial imediata para estabelecer a linha de base de contadores
        collector.read_diskstats();
        std::mem::swap(&mut collector.prev_stats, &mut collector.cur_stats);
        collector
    }

    fn refresh_disks_cache(&mut self) {
        let mounts = self.read_mount_points();
        let physical_disks = self.discover_disks();
        let mut cached = Vec::with_capacity(physical_disks.len());

        for (disk_name, model, disk_type, total_bytes) in physical_disks {
            let mut mount_points: Vec<String> = mounts
                .iter()
                .filter(|(dev, _)| Self::dev_belongs_to_disk(dev, &disk_name))
                .map(|(_, mnt)| mnt.clone())
                .collect();

            mount_points.sort();
            mount_points.dedup();

            cached.push(CachedDisk {
                name: disk_name,
                model,
                disk_type,
                total_bytes,
                mount_points,
            });
        }

        cached.sort_by(|a, b| a.name.cmp(&b.name));
        self.cached_disks = cached;
    }

    pub fn collect(&mut self) -> Vec<DiskDevice> {
        let now = Instant::now();
        let dt = now.duration_since(self.prev_time).as_secs_f64().max(0.001);
        self.prev_time = now;

        if self.tick_count > 0 && self.tick_count % 5 == 0 {
            self.refresh_disks_cache();
        }
        self.tick_count = self.tick_count.wrapping_add(1);

        self.read_diskstats();

        let mut devices = Vec::with_capacity(self.cached_disks.len());

        for disk in &self.cached_disks {
            let mut read_bps = 0.0;
            let mut write_bps = 0.0;
            let mut active_pct = 0.0;

            if let Some(cur) = self.cur_stats.get(&disk.name) {
                if let Some(prev) = self.prev_stats.get(&disk.name) {
                    let r_delta = cur.read_bytes.saturating_sub(prev.read_bytes) as f64;
                    let w_delta = cur.write_bytes.saturating_sub(prev.write_bytes) as f64;
                    let io_delta_ms = cur.io_ticks.saturating_sub(prev.io_ticks) as f64;

                    let raw_r = r_delta / dt;
                    let raw_w = w_delta / dt;
                    read_bps = if raw_r.is_finite() { raw_r.max(0.0) } else { 0.0 };
                    write_bps = if raw_w.is_finite() { raw_w.max(0.0) } else { 0.0 };
                    let total_ms = dt * 1000.0;
                    active_pct = if total_ms > 0.0 {
                        let raw_active = (io_delta_ms / total_ms) * 100.0;
                        if raw_active.is_finite() {
                            raw_active.clamp(0.0, 100.0)
                        } else {
                            0.0
                        }
                    } else {
                        0.0
                    };
                }
            }

            let histories = self.disk_histories.entry(disk.name.clone()).or_insert_with(|| {
                (vec![0.0; 60], vec![0.0; 60], vec![0.0; 60])
            });

            push_history(&mut histories.0, read_bps / (1024.0 * 1024.0)); // MB/s
            push_history(&mut histories.1, write_bps / (1024.0 * 1024.0)); // MB/s
            push_history(&mut histories.2, active_pct);

            devices.push(DiskDevice {
                name: disk.name.clone(),
                model: disk.model.clone(),
                disk_type: disk.disk_type.clone(),
                total_bytes: disk.total_bytes,
                mount_points: disk.mount_points.clone(),
                read_bytes_per_sec: read_bps,
                write_bytes_per_sec: write_bps,
                active_time_percent: active_pct,
                read_history: histories.0.clone(),
                write_history: histories.1.clone(),
                active_history: histories.2.clone(),
            });
        }

        std::mem::swap(&mut self.prev_stats, &mut self.cur_stats);
        self.disk_histories
            .retain(|name, _| devices.iter().any(|d| &d.name == name));

        devices
    }

    fn name_matches_disk(dev_name: &str, disk_name: &str) -> bool {
        if dev_name == disk_name {
            return true;
        }
        let Some(suffix) = dev_name.strip_prefix(disk_name) else {
            return false;
        };
        if suffix.is_empty() {
            return true;
        }
        let disk_ends_with_digit = disk_name.as_bytes().last().is_some_and(u8::is_ascii_digit);
        if disk_ends_with_digit {
            suffix
                .strip_prefix('p')
                .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
        } else {
            suffix.bytes().all(|b| b.is_ascii_digit())
        }
    }

    fn block_dev_matches_disk(dev_name: &str, disk_name: &str, depth: u8) -> bool {
        if Self::name_matches_disk(dev_name, disk_name) {
            return true;
        }
        if depth >= 4 {
            return false;
        }

        let slaves_path = Path::new("/sys/block").join(dev_name).join("slaves");
        if let Ok(slaves) = fs::read_dir(slaves_path) {
            for slave in slaves.flatten() {
                let s_name = slave.file_name();
                let s_str = s_name.to_string_lossy();
                if Self::block_dev_matches_disk(&s_str, disk_name, depth + 1) {
                    return true;
                }
            }
        }
        false
    }

    /// Verifica se um dispositivo montado pertence a este disco físico (direto ou via LUKS/LVM/DM)
    fn dev_belongs_to_disk(dev_path: &str, disk_name: &str) -> bool {
        let path = Path::new(dev_path);
        if let Some(raw_name) = path.file_name().and_then(|n| n.to_str()) {
            if Self::name_matches_disk(raw_name, disk_name) {
                return true;
            }
        }

        if let Ok(canonical) = fs::canonicalize(path) {
            if let Some(c_name) = canonical.file_name().and_then(|n| n.to_str()) {
                return Self::block_dev_matches_disk(c_name, disk_name, 0);
            }
        }

        false
    }

    fn discover_disks(&mut self) -> Vec<(String, String, String, u64)> {
        let mut disks = Vec::new();
        let block_path = Path::new("/sys/block");
        let Ok(entries) = fs::read_dir(block_path) else {
            return disks;
        };

        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();

            // Filtrar dispositivos virtuais, loops, network block devices e floppies
            if name.starts_with("loop")
                || name.starts_with("ram")
                || name.starts_with("zram")
                || name.starts_with("sr")
                || name.starts_with("dm-")
                || name.starts_with("nbd")
                || name.starts_with("fd")
            {
                continue;
            }

            let base = entry.path();

            let size_sectors = if read_file_into(base.join("size"), &mut self.sys_buf) {
                self.sys_buf.trim().parse::<u64>().unwrap_or(0)
            } else {
                0
            };
            let size_bytes = size_sectors.saturating_mul(512);

            if size_bytes == 0 {
                continue;
            }

            let is_removable = read_file_into(base.join("removable"), &mut self.sys_buf)
                && self.sys_buf.trim() == "1";

            let is_rotational = if read_file_into(base.join("queue/rotational"), &mut self.sys_buf) {
                self.sys_buf.trim() != "0"
            } else {
                true
            };

            let disk_type = if name.starts_with("nvme") {
                "NVMe SSD".to_string()
            } else if name.starts_with("mmcblk") {
                "eMMC / SD".to_string()
            } else if name.starts_with("vd") || name.starts_with("xvd") {
                "Disco Virtual".to_string()
            } else if is_removable {
                "Removível / USB".to_string()
            } else if !is_rotational {
                "SSD".to_string()
            } else {
                "HDD".to_string()
            };

            let model_found = read_file_into(base.join("device/model"), &mut self.sys_buf)
                || read_file_into(base.join("device/name"), &mut self.sys_buf);

            let display_model = if model_found {
                let trimmed = self.sys_buf.trim();
                if trimmed.is_empty() {
                    format!("Disk ({})", name)
                } else {
                    trimmed.to_string()
                }
            } else {
                format!("Disk ({})", name)
            };

            disks.push((name, display_model, disk_type, size_bytes));
        }

        disks
    }

    fn read_diskstats(&mut self) {
        self.cur_stats.clear();
        if !read_file_into("/proc/diskstats", &mut self.diskstats_buf) {
            return;
        }

        for line in self.diskstats_buf.lines() {
            let mut parts = line.split_whitespace();
            let Some(name) = parts.nth(2) else { continue };
            if !self.cached_disks.iter().any(|d| d.name == name) {
                continue;
            }
            let Some(sr_str) = parts.nth(2) else { continue };
            let Some(sw_str) = parts.nth(3) else { continue };
            let Some(io_str) = parts.nth(2) else { continue };
            if parts.next().is_none() {
                continue;
            }

            let sectors_read = sr_str.parse::<u64>().unwrap_or(0);
            let sectors_written = sw_str.parse::<u64>().unwrap_or(0);
            let io_ticks = io_str.parse::<u64>().unwrap_or(0);

            self.cur_stats.insert(
                name.to_string(),
                DiskRawStat {
                    read_bytes: sectors_read.saturating_mul(512),
                    write_bytes: sectors_written.saturating_mul(512),
                    io_ticks,
                },
            );
        }
    }

    fn read_mount_points(&mut self) -> Vec<(String, String)> {
        let mut list = Vec::new();
        if !read_file_into("/proc/mounts", &mut self.mounts_buf) {
            return list;
        }

        for line in self.mounts_buf.lines() {
            let mut parts = line.split_whitespace();
            if let (Some(dev), Some(mnt)) = (parts.next(), parts.next()) {
                if dev.starts_with("/dev/") {
                    list.push((dev.to_string(), mnt.to_string()));
                }
            }
        }

        list
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_disk_collector_basic() {
        let mut collector = DiskCollector::new();
        // Garante que a linha de base já foi inicializada em new()
        assert!(!collector.prev_stats.is_empty(), "DiskCollector::new() deve carregar prev_stats");

        let disks = collector.collect();
        // Na maioria dos computadores há pelo menos 1 disco físico
        if !disks.is_empty() {
            let first = &disks[0];
            assert!(!first.name.is_empty());
            assert!(first.total_bytes > 0);
            assert_eq!(first.read_history.len(), 60);
        }
    }

    #[test]
    fn test_name_matches_disk() {
        assert!(DiskCollector::name_matches_disk("sda", "sda"));
        assert!(DiskCollector::name_matches_disk("sda1", "sda"));
        assert!(DiskCollector::name_matches_disk("sda12", "sda"));
        assert!(!DiskCollector::name_matches_disk("sdaa1", "sda"));
        assert!(!DiskCollector::name_matches_disk("sdb1", "sda"));

        assert!(DiskCollector::name_matches_disk("nvme0n1", "nvme0n1"));
        assert!(DiskCollector::name_matches_disk("nvme0n1p1", "nvme0n1"));
        assert!(DiskCollector::name_matches_disk("nvme0n1p12", "nvme0n1"));
        assert!(!DiskCollector::name_matches_disk("nvme0n10p1", "nvme0n1"));
        assert!(!DiskCollector::name_matches_disk("nvme0n10", "nvme0n1"));

        assert!(DiskCollector::name_matches_disk("mmcblk0p2", "mmcblk0"));
        assert!(!DiskCollector::name_matches_disk("mmcblk0boot0", "mmcblk0"));
    }
}
