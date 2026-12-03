use std::ffi::CStr;
use std::os::raw::{c_char, c_uint};
use libloading::Library;
use crate::models::GpuDevice;

#[repr(C)]
#[derive(Default, Debug, Copy, Clone)]
struct NvmlUtilization {
    gpu: c_uint,
    memory: c_uint,
}

#[repr(C)]
#[derive(Default, Debug, Copy, Clone)]
struct NvmlMemory {
    total: u64,
    free: u64,
    used: u64,
}

type NvmlReturn = c_uint;
type NvmlDevice = *mut std::ffi::c_void;

type FnNvmlInit = unsafe extern "C" fn() -> NvmlReturn;
type FnNvmlShutdown = unsafe extern "C" fn() -> NvmlReturn;
type FnNvmlDeviceGetCount = unsafe extern "C" fn(*mut c_uint) -> NvmlReturn;
type FnNvmlDeviceGetHandleByIndex = unsafe extern "C" fn(c_uint, *mut NvmlDevice) -> NvmlReturn;
type FnNvmlDeviceGetName = unsafe extern "C" fn(NvmlDevice, *mut c_char, c_uint) -> NvmlReturn;
type FnNvmlDeviceGetUtilizationRates = unsafe extern "C" fn(NvmlDevice, *mut NvmlUtilization) -> NvmlReturn;
type FnNvmlDeviceGetMemoryInfo = unsafe extern "C" fn(NvmlDevice, *mut NvmlMemory) -> NvmlReturn;
type FnNvmlDeviceGetTemperature = unsafe extern "C" fn(NvmlDevice, c_uint, *mut c_uint) -> NvmlReturn;
type FnNvmlDeviceGetPowerUsage = unsafe extern "C" fn(NvmlDevice, *mut c_uint) -> NvmlReturn;
type FnNvmlDeviceGetClockInfo = unsafe extern "C" fn(NvmlDevice, c_uint, *mut c_uint) -> NvmlReturn;

struct CachedNvidiaGpu {
    index: u32,
    id: String,
    name: String,
}

pub struct NvidiaCollector {
    gpus: Vec<CachedNvidiaGpu>,
    get_handle_by_index: FnNvmlDeviceGetHandleByIndex,
    get_utilization_rates: FnNvmlDeviceGetUtilizationRates,
    get_memory_info: FnNvmlDeviceGetMemoryInfo,
    get_temperature: Option<FnNvmlDeviceGetTemperature>,
    get_power_usage: Option<FnNvmlDeviceGetPowerUsage>,
    get_clock_info: Option<FnNvmlDeviceGetClockInfo>,
    shutdown: Option<FnNvmlShutdown>,
    _lib: Library,
}

impl NvidiaCollector {
    pub fn try_new() -> Option<Self> {
        let lib_candidates = [
            "libnvidia-ml.so.1",
            "libnvidia-ml.so",
            "/usr/lib64/libnvidia-ml.so.1",
            "/usr/lib/x86_64-linux-gnu/libnvidia-ml.so.1",
            "/usr/lib/aarch64-linux-gnu/libnvidia-ml.so.1",
            "/usr/lib/libnvidia-ml.so.1",
        ];

        let mut loaded_lib = None;
        for candidate in lib_candidates {
            if let Ok(l) = unsafe { Library::new(candidate) } {
                loaded_lib = Some(l);
                break;
            }
        }
        let lib = loaded_lib?;

        unsafe {
            // Inicializar NVML (tenta v2, depois fallback para v1)
            let init: FnNvmlInit = if let Ok(sym) = lib.get::<FnNvmlInit>(b"nvmlInit_v2") {
                *sym
            } else if let Ok(sym) = lib.get::<FnNvmlInit>(b"nvmlInit") {
                *sym
            } else {
                return None;
            };

            if init() != 0 {
                return None;
            }

            let shutdown: Option<FnNvmlShutdown> = lib.get::<FnNvmlShutdown>(b"nvmlShutdown").ok().map(|s| *s);

            let get_device_count: FnNvmlDeviceGetCount = if let Ok(sym) = lib.get::<FnNvmlDeviceGetCount>(b"nvmlDeviceGetCount_v2") {
                *sym
            } else if let Ok(sym) = lib.get::<FnNvmlDeviceGetCount>(b"nvmlDeviceGetCount") {
                *sym
            } else {
                if let Some(sh) = shutdown { sh(); }
                return None;
            };

            let mut count: c_uint = 0;
            if get_device_count(&mut count) != 0 || count == 0 {
                if let Some(sh) = shutdown { sh(); }
                return None;
            }

            let get_handle_by_index: FnNvmlDeviceGetHandleByIndex = if let Ok(sym) = lib.get::<FnNvmlDeviceGetHandleByIndex>(b"nvmlDeviceGetHandleByIndex_v2") {
                *sym
            } else if let Ok(sym) = lib.get::<FnNvmlDeviceGetHandleByIndex>(b"nvmlDeviceGetHandleByIndex") {
                *sym
            } else {
                if let Some(sh) = shutdown { sh(); }
                return None;
            };

            let Ok(get_name) = lib.get::<FnNvmlDeviceGetName>(b"nvmlDeviceGetName").map(|s| *s) else {
                if let Some(sh) = shutdown { sh(); }
                return None;
            };
            let Ok(get_utilization_rates) = lib.get::<FnNvmlDeviceGetUtilizationRates>(b"nvmlDeviceGetUtilizationRates").map(|s| *s) else {
                if let Some(sh) = shutdown { sh(); }
                return None;
            };
            let Ok(get_memory_info) = lib.get::<FnNvmlDeviceGetMemoryInfo>(b"nvmlDeviceGetMemoryInfo").map(|s| *s) else {
                if let Some(sh) = shutdown { sh(); }
                return None;
            };

            let get_temperature = lib.get::<FnNvmlDeviceGetTemperature>(b"nvmlDeviceGetTemperature").ok().map(|s| *s);
            let get_power_usage = lib.get::<FnNvmlDeviceGetPowerUsage>(b"nvmlDeviceGetPowerUsage").ok().map(|s| *s);
            let get_clock_info = lib.get::<FnNvmlDeviceGetClockInfo>(b"nvmlDeviceGetClockInfo").ok().map(|s| *s);

            let mut gpus = Vec::with_capacity(count as usize);
            for i in 0..count {
                let mut handle: NvmlDevice = std::ptr::null_mut();
                let name = if get_handle_by_index(i, &mut handle) == 0 && !handle.is_null() {
                    let mut name_buf = [0 as c_char; 96];
                    if get_name(handle, name_buf.as_mut_ptr(), 95) == 0 {
                        name_buf[95] = 0;
                        CStr::from_ptr(name_buf.as_ptr())
                            .to_string_lossy()
                            .to_string()
                    } else {
                        format!("NVIDIA GPU {}", i)
                    }
                } else {
                    format!("NVIDIA GPU {}", i)
                };
                gpus.push(CachedNvidiaGpu {
                    index: i,
                    id: format!("nvidia-{}", i),
                    name,
                });
            }

            Some(Self {
                gpus,
                get_handle_by_index,
                get_utilization_rates,
                get_memory_info,
                get_temperature,
                get_power_usage,
                get_clock_info,
                shutdown,
                _lib: lib,
            })
        }
    }

    pub fn collect(&self) -> Vec<GpuDevice> {
        let mut devices = Vec::with_capacity(self.gpus.len());

        for gpu in &self.gpus {
            unsafe {
                let mut handle: NvmlDevice = std::ptr::null_mut();
                if (self.get_handle_by_index)(gpu.index, &mut handle) != 0 || handle.is_null() {
                    continue;
                }

                let mut util = NvmlUtilization::default();
                let usage_percent = if (self.get_utilization_rates)(handle, &mut util) == 0 {
                    (util.gpu as f64).clamp(0.0, 100.0)
                } else {
                    0.0
                };

                let mut mem = NvmlMemory::default();
                let (vram_total, vram_used) = if (self.get_memory_info)(handle, &mut mem) == 0 {
                    (mem.total, mem.used)
                } else {
                    (0, 0)
                };

                let mut temp: c_uint = 0;
                let temp_c = self.get_temperature.and_then(|f| {
                    if f(handle, 0, &mut temp) == 0 {
                        Some(temp as f64)
                    } else {
                        None
                    }
                });

                let mut pwr: c_uint = 0;
                let power_w = self.get_power_usage.and_then(|f| {
                    if f(handle, &mut pwr) == 0 {
                        Some(pwr as f64 / 1000.0) // mW -> W
                    } else {
                        None
                    }
                });

                let mut core_clk: c_uint = 0;
                let core_clock_mhz = self.get_clock_info.and_then(|f| {
                    if f(handle, 0, &mut core_clk) == 0 {
                        Some(core_clk)
                    } else {
                        None
                    }
                });

                let mut mem_clk: c_uint = 0;
                let mem_clock_mhz = self.get_clock_info.and_then(|f| {
                    if f(handle, 2, &mut mem_clk) == 0 {
                        Some(mem_clk)
                    } else {
                        None
                    }
                });

                devices.push(GpuDevice {
                    id: gpu.id.clone(),
                    name: gpu.name.clone(),
                    driver: "NVIDIA Proprietary".to_string(),
                    usage_percent,
                    vram_total_bytes: vram_total,
                    vram_used_bytes: vram_used,
                    temp_c,
                    power_w,
                    core_clock_mhz,
                    mem_clock_mhz,
                    usage_history: Vec::new(),
                    vram_history: Vec::new(),
                });
            }
        }

        devices
    }
}

impl Drop for NvidiaCollector {
    fn drop(&mut self) {
        if let Some(sh) = self.shutdown {
            unsafe {
                sh();
            }
        }
    }
}
