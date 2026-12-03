use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::Instant;
use crate::models::NetworkDevice;
use crate::telemetry::{push_history, read_file_into};
use nix::ifaddrs::getifaddrs;

struct NetRawStat {
    rx_bytes: u64,
    tx_bytes: u64,
}

pub struct NetworkCollector {
    prev_stats: HashMap<String, NetRawStat>,
    cur_stats: HashMap<String, NetRawStat>,
    prev_time: Instant,
    histories: HashMap<String, (Vec<f64>, Vec<f64>)>, // (rx, tx)
    cached_interfaces: Vec<DiscoveredIface>,
    cached_ips: HashMap<String, (Option<String>, Option<String>)>,
    tick_count: u64,
    net_dev_buf: String,
    sys_buf: String,
}

impl NetworkCollector {
    pub fn new() -> Self {
        let mut collector = Self {
            prev_stats: HashMap::new(),
            cur_stats: HashMap::new(),
            prev_time: Instant::now(),
            histories: HashMap::new(),
            cached_interfaces: Vec::new(),
            cached_ips: HashMap::new(),
            tick_count: 0,
            net_dev_buf: String::with_capacity(2048),
            sys_buf: String::with_capacity(128),
        };
        collector.refresh_interfaces_cache();
        // Amostragem inicial para estabelecer linha de base de contadores
        collector.read_proc_net_dev();
        std::mem::swap(&mut collector.prev_stats, &mut collector.cur_stats);
        collector
    }

    fn refresh_interfaces_cache(&mut self) {
        let mut interfaces = self.discover_interfaces();
        // Ordenação estável: interfaces físicas primeiro, depois por nome alfabético
        interfaces.sort_by(|a, b| b.is_physical.cmp(&a.is_physical).then_with(|| a.name.cmp(&b.name)));
        self.cached_interfaces = interfaces;
        self.cached_ips = Self::read_ip_addresses();
    }

    pub fn collect(&mut self) -> Vec<NetworkDevice> {
        let now = Instant::now();
        let dt = now.duration_since(self.prev_time).as_secs_f64().max(0.001);
        self.prev_time = now;

        self.read_proc_net_dev();

        let tracked_mismatch = self
            .cached_interfaces
            .iter()
            .any(|i| !self.cur_stats.contains_key(&i.name));
        if tracked_mismatch || (self.tick_count > 0 && self.tick_count % 5 == 0) {
            self.refresh_interfaces_cache();
        }
        self.tick_count = self.tick_count.wrapping_add(1);

        let mut devices = Vec::with_capacity(self.cached_interfaces.len());

        for iface in &self.cached_interfaces {
            let mut rx_bps = 0.0;
            let mut tx_bps = 0.0;

            if let Some(cur) = self.cur_stats.get(&iface.name) {
                if let Some(prev) = self.prev_stats.get(&iface.name) {
                    let rx_delta = cur.rx_bytes.saturating_sub(prev.rx_bytes) as f64;
                    let tx_delta = cur.tx_bytes.saturating_sub(prev.tx_bytes) as f64;
                    let raw_rx = rx_delta / dt;
                    let raw_tx = tx_delta / dt;
                    rx_bps = if raw_rx.is_finite() { raw_rx.max(0.0) } else { 0.0 };
                    tx_bps = if raw_tx.is_finite() { raw_tx.max(0.0) } else { 0.0 };
                }
            }

            let history = self.histories.entry(iface.name.clone()).or_insert_with(|| {
                (vec![0.0; 60], vec![0.0; 60])
            });

            push_history(&mut history.0, rx_bps);
            push_history(&mut history.1, tx_bps);

            let (ipv4, ipv6) = self
                .cached_ips
                .get(&iface.name)
                .cloned()
                .unwrap_or((None, None));

            devices.push(NetworkDevice {
                name: iface.name.clone(),
                display_name: iface.display_name.clone(),
                is_wireless: iface.is_wireless,
                rx_bytes_per_sec: rx_bps,
                tx_bytes_per_sec: tx_bps,
                link_speed_mbps: iface.speed_mbps,
                ipv4,
                ipv6,
                mac: iface.mac.clone(),
                rx_history: history.0.clone(),
                tx_history: history.1.clone(),
            });
        }

        std::mem::swap(&mut self.prev_stats, &mut self.cur_stats);
        self.histories
            .retain(|name, _| devices.iter().any(|d| &d.name == name));

        devices
    }

    fn is_virtual_container_iface(name: &str) -> bool {
        const VIRTUAL_PREFIXES: &[&str] = &[
            "veth", "docker", "br-", "virbr", "cni", "podman", "lxc", "lxd", "flannel", "cali",
        ];
        VIRTUAL_PREFIXES
            .iter()
            .any(|prefix| name.starts_with(prefix))
    }

    fn read_iface_details(&mut self, name: &str, base: &Path) -> DiscoveredIface {
        let mut p = base.to_path_buf();

        p.push("device");
        let is_physical = p.exists();
        p.pop();

        p.push("wireless");
        let has_wireless = p.exists();
        p.pop();
        let is_wireless = has_wireless || {
            p.push("phy80211");
            let ok = p.exists();
            p.pop();
            ok
        };

        p.push("address");
        let mac = if read_file_into(&p, &mut self.sys_buf) {
            let s = self.sys_buf.trim();
            if !s.is_empty() && s != "00:00:00:00:00:00" {
                Some(s.to_string())
            } else {
                None
            }
        } else {
            None
        };
        p.pop();

        p.push("speed");
        let speed_mbps = if read_file_into(&p, &mut self.sys_buf) {
            self.sys_buf
                .trim()
                .parse::<u64>()
                .ok()
                .filter(|&sp| sp > 0 && sp < 1_000_000)
        } else {
            None
        };
        p.pop();

        let display_name = if is_wireless {
            format!("Wi-Fi ({})", name)
        } else if name.starts_with("en") || name.starts_with("eth") {
            format!("Ethernet ({})", name)
        } else if name.starts_with("tun") || name.starts_with("wg") || name.starts_with("tap") {
            format!("VPN ({})", name)
        } else {
            format!("Adapter ({})", name)
        };

        DiscoveredIface {
            name: name.to_string(),
            display_name,
            is_physical,
            is_wireless,
            mac,
            speed_mbps,
        }
    }

    fn discover_interfaces(&mut self) -> Vec<DiscoveredIface> {
        let mut list = Vec::new();
        let net_path = Path::new("/sys/class/net");
        let Ok(entries) = fs::read_dir(net_path) else {
            return list;
        };

        let mut fallback_candidates: Vec<(String, std::path::PathBuf)> = Vec::new();

        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name == "lo" {
                continue;
            }

            let mut p = entry.path();
            if Self::is_virtual_container_iface(&name) {
                fallback_candidates.push((name, p));
                continue;
            }

            p.push("operstate");
            let is_down = if read_file_into(&p, &mut self.sys_buf) {
                self.sys_buf.trim() == "down"
            } else {
                false
            };
            p.pop();

            p.push("device");
            let is_physical = p.exists();
            p.pop();

            let is_vpn = name.starts_with("tun") || name.starts_with("wg") || name.starts_with("tap");
            if is_physical || !is_down || is_vpn {
                list.push(self.read_iface_details(&name, &p));
            } else {
                fallback_candidates.push((name, p));
            }
        }

        // Se nenhuma interface foi qualificada, usa o fallback apenas nesse caso
        if list.is_empty() {
            for (name, path) in fallback_candidates {
                list.push(self.read_iface_details(&name, &path));
            }
        }

        list
    }

    fn read_proc_net_dev(&mut self) {
        self.cur_stats.clear();
        if !read_file_into("/proc/net/dev", &mut self.net_dev_buf) {
            return;
        }

        for line in self.net_dev_buf.lines().skip(2) {
            let mut parts = line.split(':');
            let Some(iface_name) = parts.next() else { continue };
            let Some(stats_str) = parts.next() else { continue };

            let trimmed = iface_name.trim();
            if trimmed == "lo" {
                continue;
            }
            let name = trimmed.to_string();
            let mut nums = stats_str
                .split_whitespace()
                .filter_map(|s| s.parse::<u64>().ok());

            if let (Some(rx_bytes), Some(tx_bytes)) = (nums.next(), nums.nth(7)) {
                self.cur_stats.insert(name, NetRawStat { rx_bytes, tx_bytes });
            }
        }
    }

    fn read_ip_addresses() -> HashMap<String, (Option<String>, Option<String>)> {
        let mut map: HashMap<String, (Option<String>, Option<String>)> = HashMap::new();

        if let Ok(ifaddrs) = getifaddrs() {
            for ifa in ifaddrs {
                let name = ifa.interface_name;
                let entry = map.entry(name).or_insert((None, None));

                if let Some(addr) = ifa.address {
                    if let Some(sock_in) = addr.as_sockaddr_in() {
                        let ip = std::net::Ipv4Addr::from(sock_in.ip()).to_string();
                        if entry.0.is_none() {
                            entry.0 = Some(ip);
                        }
                    } else if let Some(sock_in6) = addr.as_sockaddr_in6() {
                        let ip = std::net::Ipv6Addr::from(sock_in6.ip()).to_string();
                        if entry.1.is_none() && !ip.starts_with("fe80") {
                            entry.1 = Some(ip);
                        }
                    }
                }
            }
        }

        map
    }
}

#[derive(Clone, Debug)]
struct DiscoveredIface {
    name: String,
    display_name: String,
    is_physical: bool,
    is_wireless: bool,
    mac: Option<String>,
    speed_mbps: Option<u64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_network_collector_basic() {
        let mut collector = NetworkCollector::new();
        assert!(!collector.prev_stats.is_empty(), "NetworkCollector::new() deve carregar prev_stats");

        let devices = collector.collect();
        assert!(!devices.is_empty(), "Deve encontrar ao menos uma interface de rede");
        let first = &devices[0];
        assert!(!first.name.is_empty());
        assert_eq!(first.rx_history.len(), 60);
    }
}
