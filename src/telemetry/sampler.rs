use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use async_channel::{Sender, TrySendError};

use crate::models::SystemSnapshot;
use crate::telemetry::cpu::CpuCollector;
use crate::telemetry::disk::DiskCollector;
use crate::telemetry::gpu::GpuCollector;
use crate::telemetry::memory::MemoryCollector;
use crate::telemetry::network::NetworkCollector;
use crate::telemetry::process::ProcessCollector;

struct SamplerState {
    running: bool,
    interval_ms: u64,
    wake_generation: u64,
}

pub struct SamplerController {
    shared: Arc<(Mutex<SamplerState>, Condvar)>,
}

impl SamplerController {
    pub fn set_interval_ms(&self, ms: u64) {
        let (lock, cvar) = &*self.shared;
        let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
        if state.interval_ms != ms {
            state.interval_ms = ms;
            state.wake_generation = state.wake_generation.wrapping_add(1);
            cvar.notify_all();
        }
    }

    pub fn set_paused(&self, paused: bool) {
        let (lock, cvar) = &*self.shared;
        let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
        let running = !paused;
        if state.running != running {
            state.running = running;
            state.wake_generation = state.wake_generation.wrapping_add(1);
            cvar.notify_all();
        }
    }
}

pub struct Sampler;

impl Sampler {
    pub fn start(
        initial_interval_ms: u64,
        tx: Sender<SystemSnapshot>,
    ) -> SamplerController {
        let shared = Arc::new((
            Mutex::new(SamplerState {
                running: true,
                interval_ms: initial_interval_ms,
                wake_generation: 0,
            }),
            Condvar::new(),
        ));

        let shared_clone = shared.clone();

        thread::Builder::new()
            .name("rtop-telemetry-sampler".to_string())
            .spawn(move || {
                let mut cpu_collector = CpuCollector::new();
                let mut mem_collector = MemoryCollector::new();
                let mut disk_collector = DiskCollector::new();
                let mut net_collector = NetworkCollector::new();
                let mut gpu_collector = GpuCollector::new();
                let mut proc_collector = ProcessCollector::new();

                // Breve calibração inicial (100ms) para que o primeiro snapshot já possua
                // taxas reais de variação (CPU%, Disco MB/s, Rede KB/s) sem exibir zeros
                thread::sleep(Duration::from_millis(100));

                let (lock, cvar) = &*shared_clone;

                loop {
                    let gen_at_sample = {
                        let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
                        while !state.running || state.interval_ms == 0 {
                            state = cvar.wait(state).unwrap_or_else(|e| e.into_inner());
                        }
                        state.wake_generation
                    };

                    let sample_start = Instant::now();

                    // 1. Processos primeiro para fornecer total_processes e total_threads para a CPU
                    let (processes, total_procs, total_threads) = proc_collector.collect();

                    // 2. CPU
                    let cpu = cpu_collector.collect(total_procs, total_threads);

                    // 3. Memória
                    let memory = mem_collector.collect();

                    // 4. Discos
                    let disks = disk_collector.collect();

                    // 5. Rede
                    let networks = net_collector.collect();

                    // 6. GPUs
                    let gpus = gpu_collector.collect();

                    let snapshot = SystemSnapshot {
                        timestamp: Instant::now(),
                        cpu,
                        memory,
                        disks,
                        networks,
                        gpus,
                        processes,
                    };

                    match tx.try_send(snapshot) {
                        Ok(()) | Err(TrySendError::Full(_)) => {
                            // Canal cheio: ignora amostra excedente sem bloquear o coletor
                        }
                        Err(TrySendError::Closed(_)) => {
                            // Canal fechado, encerrando thread
                            break;
                        }
                    }

                    // Aguarda até o próximo intervalo, acordando imediatamente se intervalo ou pausa mudar
                    let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
                    loop {
                        if !state.running || state.interval_ms == 0 {
                            // Pausado: volta ao topo do loop para aguardar despausa sem fazer polling
                            break;
                        }

                        let target = Duration::from_millis(state.interval_ms);
                        let elapsed = sample_start.elapsed();
                        if elapsed >= target {
                            break;
                        }

                        let remaining = target - elapsed;
                        let current_gen = state.wake_generation;
                        let (new_state, timeout_res) = cvar
                            .wait_timeout(state, remaining)
                            .unwrap_or_else(|e| e.into_inner());
                        state = new_state;

                        if timeout_res.timed_out() {
                            break;
                        }
                        // Se acordou por mudança de configuração (set_interval_ms / set_paused),
                        // reavalia imediatamente com o novo target ou estado de pausa.
                        if state.wake_generation != current_gen || state.wake_generation != gen_at_sample {
                            continue;
                        }
                    }
                }
            })
            .expect("Failed to spawn telemetry sampler thread");

        SamplerController { shared }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sampler_initial_snapshot() {
        let (tx, rx) = async_channel::bounded(5);
        let _controller = Sampler::start(200, tx);

        // O primeiro snapshot deve chegar rapidamente e conter discos, redes e GPUs já preenchidos
        let snapshot = rx.recv_blocking().expect("Sampler deve enviar snapshot");
        assert!(!snapshot.cpu.model_name.is_empty());
        assert!(snapshot.memory.total_bytes > 0);
        assert!(!snapshot.disks.is_empty(), "Primeiro snapshot já deve conter discos");
        assert!(!snapshot.networks.is_empty(), "Primeiro snapshot já deve conter redes");
        assert!(!snapshot.gpus.is_empty(), "Primeiro snapshot já deve conter GPUs");
        assert!(!snapshot.processes.is_empty(), "Primeiro snapshot já deve conter processos");
    }

    #[test]
    fn test_sampler_immediate_wakeup_on_interval_change() {
        let (tx, rx) = async_channel::bounded(5);
        let controller = Sampler::start(5000, tx);

        // Consome o snapshot inicial
        let _ = rx.recv_blocking().expect("Snapshot inicial");

        // Reduz o intervalo de 5000ms para 50ms e mede o tempo até o próximo snapshot
        let t0 = Instant::now();
        controller.set_interval_ms(50);
        let _ = rx.recv_blocking().expect("Segundo snapshot após mudança de intervalo");
        let elapsed = t0.elapsed();

        assert!(
            elapsed < Duration::from_millis(1000),
            "Sampler deveria acordar imediatamente ao reduzir intervalo de 5000ms para 50ms, levou {:?}",
            elapsed
        );
    }
}
