use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;
use crate::models::ProcessInfo;
use crate::telemetry::{read_bytes_into, read_file_into};
use nix::sys::signal::{kill, Signal};
use nix::unistd::{geteuid, Pid, Uid, User};

struct PrevProcStat {
    start_time: u64,
    cpu_time_ticks: u64,
    read_bytes: u64,
    write_bytes: u64,
}

#[derive(Clone)]
struct StaticProcInfo {
    start_time: u64,
    cmdline: Arc<str>,
    exe_path: Arc<str>,
    is_app: bool,
}

struct ParsedStat<'a> {
    comm: &'a str,
    state_char: &'a str,
    ppid: u32,
    utime: u64,
    stime: u64,
    num_threads: u32,
    start_time: u64,
}

pub struct ProcessCollector {
    prev_stats: HashMap<u32, PrevProcStat>,
    cur_stats: HashMap<u32, PrevProcStat>,
    static_cache: HashMap<u32, StaticProcInfo>,
    prev_time: Instant,
    user_cache: HashMap<u32, Arc<str>>,
    clock_ticks: f64,
    page_size: u64,
    my_uid: u32,
    is_root: bool,
    stat_buf: String,
    statm_buf: String,
    io_buf: String,
    cgroup_buf: String,
    cmdline_buf: Vec<u8>,
    path_buf: PathBuf,
}

impl ProcessCollector {
    pub fn new() -> Self {
        // Ticks por segundo no Linux (usualmente 100)
        let ticks = unsafe { libc::sysconf(libc::_SC_CLK_TCK) as f64 };
        let clock_ticks = if ticks.is_finite() && ticks > 0.0 {
            ticks
        } else {
            100.0
        };

        let ps = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
        let page_size = if ps > 0 { ps as u64 } else { 4096 };
        let my_uid = geteuid().as_raw();

        let mut collector = Self {
            prev_stats: HashMap::with_capacity(512),
            cur_stats: HashMap::with_capacity(512),
            static_cache: HashMap::with_capacity(512),
            prev_time: Instant::now(),
            user_cache: HashMap::with_capacity(32),
            clock_ticks,
            page_size,
            my_uid,
            is_root: my_uid == 0,
            stat_buf: String::with_capacity(512),
            statm_buf: String::with_capacity(128),
            io_buf: String::with_capacity(256),
            cgroup_buf: String::with_capacity(256),
            cmdline_buf: Vec::with_capacity(512),
            path_buf: PathBuf::with_capacity(64),
        };

        // Amostragem inicial rápida para preencher os ticks base dos processos
        collector.warmup();
        collector
    }

    fn parse_proc_stat(content: &str) -> Option<ParsedStat<'_>> {
        // /proc/[pid]/stat tem o comm entre parênteses: pid (comm) state ppid ...
        let open_paren = content.find('(')?;
        let close_paren = content.rfind(')')?;
        if close_paren <= open_paren {
            return None;
        }

        let comm = &content[open_paren + 1..close_paren];
        let after_comm = content.get(close_paren + 1..)?.trim_start();

        let mut state_char = "S";
        let mut ppid = 0u32;
        let mut utime = 0u64;
        let mut stime = 0u64;
        let mut num_threads = 1u32;
        let mut start_time = 0u64;
        let mut field_count = 0usize;

        for (idx, field) in after_comm.split_whitespace().enumerate() {
            field_count = idx + 1;
            match idx {
                0 => state_char = field,
                1 => ppid = field.parse().unwrap_or(0),
                11 => utime = field.parse().unwrap_or(0),
                12 => stime = field.parse().unwrap_or(0),
                17 => num_threads = field.parse().unwrap_or(1),
                19 => {
                    start_time = field.parse().unwrap_or(0);
                    break;
                }
                _ => {}
            }
        }

        if field_count < 20 {
            return None;
        }

        Some(ParsedStat {
            comm,
            state_char,
            ppid,
            utime,
            stime,
            num_threads,
            start_time,
        })
    }

    /// Executa uma leitura inicial rápida de /proc para registrar ticks de partida
    fn warmup(&mut self) {
        let proc_path = Path::new("/proc");
        let Ok(entries) = fs::read_dir(proc_path) else {
            return;
        };

        for entry in entries.flatten() {
            let file_name = entry.file_name();
            let name_str = file_name.to_string_lossy();
            let Ok(pid) = name_str.parse::<u32>() else {
                continue;
            };

            self.path_buf.clear();
            self.path_buf.push("/proc");
            self.path_buf.push(&file_name);

            self.path_buf.push("stat");
            let ok = read_file_into(&self.path_buf, &mut self.stat_buf);
            self.path_buf.pop();
            if !ok {
                continue;
            }

            let Some(parsed) = Self::parse_proc_stat(&self.stat_buf) else {
                continue;
            };

            let total_cpu_time = parsed.utime.saturating_add(parsed.stime);
            let start_time = parsed.start_time;

            let (read_bytes, write_bytes) = if self.is_root
                || fs::metadata(&self.path_buf).is_ok_and(|m| m.uid() == self.my_uid)
            {
                self.path_buf.push("io");
                let io = Self::read_proc_io(&self.path_buf, &mut self.io_buf);
                self.path_buf.pop();
                io
            } else {
                (0, 0)
            };

            self.prev_stats.insert(
                pid,
                PrevProcStat {
                    start_time,
                    cpu_time_ticks: total_cpu_time,
                    read_bytes,
                    write_bytes,
                },
            );
        }
    }

    pub fn collect(&mut self) -> (Vec<ProcessInfo>, u32, u32) {
        let now = Instant::now();
        let raw_dt = now.duration_since(self.prev_time).as_secs_f64();
        let dt = if raw_dt.is_finite() && raw_dt > 0.001 {
            raw_dt
        } else {
            0.001
        };
        self.prev_time = now;

        let mut processes = Vec::with_capacity(self.prev_stats.len().max(128));
        let mut total_threads = 0u32;
        self.cur_stats.clear();

        let proc_path = Path::new("/proc");
        let Ok(entries) = fs::read_dir(proc_path) else {
            return (processes, 0, 0);
        };

        for entry in entries.flatten() {
            let file_name = entry.file_name();
            let name_str = file_name.to_string_lossy();
            let Ok(pid) = name_str.parse::<u32>() else {
                continue;
            };

            self.path_buf.clear();
            self.path_buf.push("/proc");
            self.path_buf.push(&file_name);

            // 1. Lê stat
            self.path_buf.push("stat");
            let ok = read_file_into(&self.path_buf, &mut self.stat_buf);
            self.path_buf.pop();
            if !ok {
                continue;
            }

            let Some(parsed) = Self::parse_proc_stat(&self.stat_buf) else {
                continue;
            };

            let comm = parsed.comm.to_string();
            let status_str = match parsed.state_char {
                "R" => "Running",
                "S" => "Sleeping",
                "D" => "Disk Sleep",
                "Z" => "Zombie",
                "T" | "t" => "Stopped",
                "I" => "Idle",
                _ => "Sleeping",
            };
            let ppid = parsed.ppid;
            let total_cpu_time = parsed.utime.saturating_add(parsed.stime);
            let num_threads = parsed.num_threads;
            let start_time = parsed.start_time;

            // 2. Lê statm para memória RSS
            let mut rss_bytes = 0u64;
            self.path_buf.push("statm");
            if read_file_into(&self.path_buf, &mut self.statm_buf) {
                let mut sm_fields = self.statm_buf.split_whitespace();
                let _size = sm_fields.next();
                if let Some(resident) = sm_fields.next().and_then(|s| s.parse::<u64>().ok()) {
                    rss_bytes = resident.saturating_mul(self.page_size);
                }
            }
            self.path_buf.pop();

            // 3. UID via metadata do diretório /proc/[pid] (ignora processo se já encerrou)
            let Ok(meta) = fs::metadata(&self.path_buf) else {
                continue;
            };
            let uid = meta.uid();
            let user = self.get_user_name(uid);
            total_threads = total_threads.saturating_add(num_threads);

            // 4. Informações estáticas cacheadas por (pid, start_time): cmdline, exe_path, cgroup/is_app
            let static_info = if let Some(cached) = self.static_cache.get(&pid) {
                if cached.start_time == start_time {
                    Some(cached.clone())
                } else {
                    None
                }
            } else {
                None
            };

            let static_info = match static_info {
                Some(info) => info,
                None => {
                    self.path_buf.push("cmdline");
                    let cmdline: Arc<str> = if read_bytes_into(&self.path_buf, &mut self.cmdline_buf) {
                        let mut cmd = String::new();
                        for part in self.cmdline_buf.split(|&b| b == 0).filter(|p| !p.is_empty()) {
                            if !cmd.is_empty() {
                                cmd.push(' ');
                            }
                            cmd.push_str(&String::from_utf8_lossy(part));
                        }
                        Arc::from(cmd)
                    } else {
                        Arc::from("")
                    };
                    self.path_buf.pop();

                    self.path_buf.push("exe");
                    let exe_path: Arc<str> = fs::read_link(&self.path_buf)
                        .map(|p| Arc::from(p.to_string_lossy().as_ref()))
                        .unwrap_or_else(|_| Arc::from(comm.as_str()));
                    self.path_buf.pop();

                    self.path_buf.push("cgroup");
                    let has_cgroup = read_file_into(&self.path_buf, &mut self.cgroup_buf);
                    self.path_buf.pop();
                    let cgroup = if has_cgroup { self.cgroup_buf.as_str() } else { "" };

                    let is_app = cgroup.contains("app.slice")
                        || cgroup.contains("app-")
                        || cgroup.contains("flatpak")
                        || (!cmdline.is_empty()
                            && (exe_path.starts_with("/usr/bin")
                                || exe_path.starts_with("/opt")
                                || exe_path.starts_with("/app"))
                            && !comm.starts_with("kworker"));

                    let info = StaticProcInfo {
                        start_time,
                        cmdline,
                        exe_path,
                        is_app,
                    };
                    self.static_cache.insert(pid, info.clone());
                    info
                }
            };

            // 5. Lê I/O (/proc/[pid]/io apenas quando acessível ao UID atual)
            let (read_bytes, write_bytes) = if self.is_root || uid == self.my_uid {
                self.path_buf.push("io");
                let io = Self::read_proc_io(&self.path_buf, &mut self.io_buf);
                self.path_buf.pop();
                io
            } else {
                (0, 0)
            };

            // Cálculo delta CPU e Disco (somente se for a mesma instância do processo via start_time)
            let mut cpu_percent = 0.0;
            let mut disk_read_bps = 0.0;
            let mut disk_write_bps = 0.0;

            if let Some(prev) = self.prev_stats.get(&pid) {
                if prev.start_time == start_time && self.clock_ticks > 0.0 && dt > 0.0 {
                    let cpu_delta_ticks = total_cpu_time.saturating_sub(prev.cpu_time_ticks) as f64;
                    let cpu_sec = cpu_delta_ticks / self.clock_ticks;
                    let raw_cpu = (cpu_sec / dt) * 100.0;
                    cpu_percent = if raw_cpu.is_finite() {
                        raw_cpu.max(0.0)
                    } else {
                        0.0
                    };

                    let r_delta = read_bytes.saturating_sub(prev.read_bytes) as f64;
                    let w_delta = write_bytes.saturating_sub(prev.write_bytes) as f64;
                    let raw_r = r_delta / dt;
                    let raw_w = w_delta / dt;
                    disk_read_bps = if raw_r.is_finite() { raw_r.max(0.0) } else { 0.0 };
                    disk_write_bps = if raw_w.is_finite() { raw_w.max(0.0) } else { 0.0 };
                }
            }

            self.cur_stats.insert(
                pid,
                PrevProcStat {
                    start_time,
                    cpu_time_ticks: total_cpu_time,
                    read_bytes,
                    write_bytes,
                },
            );

            let display_name = if !comm.is_empty() {
                comm
            } else {
                name_str.to_string()
            };

            processes.push(ProcessInfo {
                pid,
                ppid,
                name: display_name,
                cmdline: static_info.cmdline,
                exe_path: static_info.exe_path,
                user,
                status: status_str,
                cpu_percent,
                memory_rss_bytes: rss_bytes,
                disk_read_bytes_per_sec: disk_read_bps,
                disk_write_bytes_per_sec: disk_write_bps,
                threads: num_threads,
                is_app: static_info.is_app,
            });
        }

        std::mem::swap(&mut self.prev_stats, &mut self.cur_stats);
        self.static_cache.retain(|pid, _| self.prev_stats.contains_key(pid));

        let total_processes = processes.len() as u32;

        (processes, total_processes, total_threads)
    }

    fn read_proc_io(io_path: &Path, buf: &mut String) -> (u64, u64) {
        if read_file_into(io_path, buf) {
            let mut read_bytes = 0u64;
            let mut write_bytes = 0u64;
            for line in buf.lines() {
                if let Some(val) = line.strip_prefix("read_bytes:") {
                    read_bytes = val.trim().parse().unwrap_or(0);
                } else if let Some(val) = line.strip_prefix("write_bytes:") {
                    write_bytes = val.trim().parse().unwrap_or(0);
                }
            }
            (read_bytes, write_bytes)
        } else {
            (0, 0)
        }
    }

    fn get_user_name(&mut self, uid: u32) -> Arc<str> {
        if let Some(name) = self.user_cache.get(&uid) {
            return name.clone();
        }

        let name: Arc<str> = match User::from_uid(Uid::from_raw(uid)) {
            Ok(Some(u)) => Arc::from(u.name),
            _ => Arc::from(uid.to_string()),
        };

        self.user_cache.insert(uid, name.clone());
        name
    }

    pub fn terminate(pid: u32) -> Result<(), nix::errno::Errno> {
        kill(Pid::from_raw(pid as i32), Signal::SIGTERM)
    }

    pub fn kill(pid: u32) -> Result<(), nix::errno::Errno> {
        kill(Pid::from_raw(pid as i32), Signal::SIGKILL)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_process_collector_basic() {
        let mut collector = ProcessCollector::new();
        assert!(!collector.prev_stats.is_empty(), "ProcessCollector deve executar warmup inicial");

        let (procs, total_procs, total_threads) = collector.collect();
        assert!(total_procs > 0, "Deve listar processos ativos do sistema");
        assert!(total_threads >= total_procs);
        assert_eq!(procs.len() as u32, total_procs);

        // Encontra o processo atual (PID do teste)
        let my_pid = std::process::id();
        let found = procs.iter().find(|p| p.pid == my_pid);
        assert!(found.is_some(), "Processo atual deve estar presente");
        assert!(collector.static_cache.contains_key(&my_pid), "Cache estático deve conter o PID atual");
        assert!(!collector.user_cache.is_empty(), "Cache de usuários deve estar populado");

        // Segunda coleta deve reutilizar o cache sem erros
        let (procs2, _, _) = collector.collect();
        let found2 = procs2.iter().find(|p| p.pid == my_pid).unwrap();
        assert_eq!(found.unwrap().exe_path, found2.exe_path);
    }
}
