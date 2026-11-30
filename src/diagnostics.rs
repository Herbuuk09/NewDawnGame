use macroquad::prelude::*;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::panic;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Once};
use std::thread;
use std::time::Duration;
use std::time::{SystemTime, UNIX_EPOCH};

static CRASH_LOGGER: Once = Once::new();

/// Installs a release-safe panic hook. The game uses a Windows subsystem, so
/// panic output cannot be relied on in a console; always write an English log.
pub fn install_crash_logger() {
    CRASH_LOGGER.call_once(|| {
        panic::set_hook(Box::new(|panic_info| {
            let base = crate::paths::game_dir();
            let folder = base.join("crash logs");
            let _ = std::fs::create_dir_all(&folder);
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or_default();
            let path = folder.join(format!("crash_{}.txt", stamp));
            let thread_name = std::thread::current()
                .name()
                .unwrap_or("unnamed")
                .to_string();
            let backtrace = std::backtrace::Backtrace::force_capture();
            let report = format!(
                "New Dawn crash report\n\nTimestamp (unix ms): {}\nThread: {}\nPanic: {}\n\nBacktrace:\n{}\n",
                stamp, thread_name, panic_info, backtrace
            );
            let _ = std::fs::write(path, report);
        }));
    });
}

#[derive(Clone, Copy)]
pub struct Snapshot {
    pub process_ram_mb: u64,
    pub physical_memory_percent: u32,
    pub gpu_percent: Option<f32>,
}

/// F3 ekranindaki sistem bilgisi. Olcum (ozellikle GPU kullanimi: her seferinde
/// nvidia-smi ya da PowerShell sureci baslatir, yuzlerce ms islemci yer) SADECE
/// F3 acikken yapilir. Eskiden oyun boyunca her saniye calisiyordu.
pub struct Diagnostics {
    snapshot: Snapshot,
    receiver: Option<Receiver<Snapshot>>,
    /// Son istegin zamani (ms); is parcacigi bundan 3 sn sonra durur
    last_request: Arc<AtomicU64>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl Diagnostics {
    pub fn new() -> Self {
        Self {
            snapshot: Snapshot {
                process_ram_mb: 0,
                physical_memory_percent: 0,
                gpu_percent: None,
            },
            receiver: None,
            last_request: Arc::new(AtomicU64::new(0)),
        }
    }

    /// F3 acikken her karede cagrilir
    pub fn update(&mut self, _dt: f32) -> Snapshot {
        self.last_request.store(now_ms(), Ordering::Relaxed);
        let receiver = self.receiver.get_or_insert_with(|| {
            let (sender, receiver) = mpsc::channel();
            let last_request = Arc::clone(&self.last_request);
            thread::spawn(move || loop {
                let idle = now_ms().saturating_sub(last_request.load(Ordering::Relaxed)) > 3000;
                if !idle && sender.send(sample()).is_err() {
                    return;
                }
                thread::sleep(Duration::from_secs(1));
            });
            receiver
        });
        while let Ok(snapshot) = receiver.try_recv() {
            self.snapshot = snapshot;
        }
        self.snapshot
    }
}

pub fn save_screenshot() -> Result<String, String> {
    let base = crate::paths::game_dir();
    let folder = base.join("screenshots");
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_millis();
    let path = folder.join(format!("screenshot_{}.png", stamp));
    get_screen_data().export_png(path.to_string_lossy().as_ref());
    Ok(path.to_string_lossy().to_string())
}

#[cfg(windows)]
#[repr(C)]
struct MemoryStatusEx {
    length: u32,
    memory_load: u32,
    total_phys: u64,
    avail_phys: u64,
    total_page_file: u64,
    avail_page_file: u64,
    total_virtual: u64,
    avail_virtual: u64,
    avail_extended_virtual: u64,
}

#[cfg(windows)]
#[repr(C)]
struct ProcessMemoryCounters {
    cb: u32,
    page_fault_count: u32,
    peak_working_set_size: usize,
    working_set_size: usize,
    quota_peak_paged_pool_usage: usize,
    quota_paged_pool_usage: usize,
    quota_peak_non_paged_pool_usage: usize,
    quota_non_paged_pool_usage: usize,
    pagefile_usage: usize,
    peak_pagefile_usage: usize,
    /// PROCESS_MEMORY_COUNTERS_EX: surecin kendine ayirdigi bellek
    private_usage: usize,
}

/// Bu surecin bellegi (MB): (calisma kumesi, private, en yuksek calisma kumesi)
pub fn process_memory_mb() -> (f64, f64, f64) {
    #[cfg(windows)]
    unsafe {
        let mut c: ProcessMemoryCounters = std::mem::zeroed();
        c.cb = std::mem::size_of::<ProcessMemoryCounters>() as u32;
        if GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) != 0 {
            let mb = |v: usize| v as f64 / (1024.0 * 1024.0);
            return (mb(c.working_set_size), mb(c.private_usage), mb(c.peak_working_set_size));
        }
    }
    (0.0, 0.0, 0.0)
}

#[cfg(windows)]
#[link(name = "psapi")]
extern "system" {
    fn GlobalMemoryStatusEx(status: *mut MemoryStatusEx) -> i32;
    fn GetCurrentProcess() -> *mut std::ffi::c_void;
    fn GetProcessMemoryInfo(
        process: *mut std::ffi::c_void,
        counters: *mut ProcessMemoryCounters,
        size: u32,
    ) -> i32;
}

fn sample() -> Snapshot {
    #[cfg(windows)]
    unsafe {
        let mut memory = MemoryStatusEx {
            length: std::mem::size_of::<MemoryStatusEx>() as u32,
            memory_load: 0,
            total_phys: 0,
            avail_phys: 0,
            total_page_file: 0,
            avail_page_file: 0,
            total_virtual: 0,
            avail_virtual: 0,
            avail_extended_virtual: 0,
        };
        let physical_memory_percent = if GlobalMemoryStatusEx(&mut memory) != 0 {
            memory.memory_load
        } else {
            0
        };
        let mut process = ProcessMemoryCounters {
            cb: std::mem::size_of::<ProcessMemoryCounters>() as u32,
            page_fault_count: 0,
            peak_working_set_size: 0,
            working_set_size: 0,
            quota_peak_paged_pool_usage: 0,
            quota_paged_pool_usage: 0,
            quota_peak_non_paged_pool_usage: 0,
            quota_non_paged_pool_usage: 0,
            pagefile_usage: 0,
            peak_pagefile_usage: 0,
            private_usage: 0,
        };
        let process_ram_mb =
            if GetProcessMemoryInfo(GetCurrentProcess(), &mut process, process.cb) != 0 {
                (process.working_set_size / (1024 * 1024)) as u64
            } else {
                0
            };
        return Snapshot {
            process_ram_mb,
            physical_memory_percent,
            gpu_percent: gpu_usage(),
        };
    }

    #[cfg(not(windows))]
    Snapshot {
        process_ram_mb: 0,
        physical_memory_percent: 0,
        gpu_percent: None,
    }
}

fn gpu_usage() -> Option<f32> {
    #[cfg(windows)]
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let mut nvidia = Command::new("nvidia-smi");
    #[cfg(windows)]
    nvidia.creation_flags(CREATE_NO_WINDOW);
    if let Ok(output) = nvidia
        .args([
            "--query-gpu=utilization.gpu",
            "--format=csv,noheader,nounits",
        ])
        .output()
    {
        let values: Vec<f32> = String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter_map(|line| line.trim().parse::<f32>().ok())
            .collect();
        if !values.is_empty() {
            return Some(values.iter().sum::<f32>() / values.len() as f32);
        }
    }

    // NVIDIA olmayan sistemlerde Windows'un GPU Engine sayacını dene.
    let command = "(Get-Counter '\\GPU Engine(*)\\Utilization Percentage').CounterSamples | ForEach-Object {$_.CookedValue} | Measure-Object -Maximum | Select-Object -ExpandProperty Maximum";
    let mut powershell = Command::new("powershell");
    #[cfg(windows)]
    powershell.creation_flags(CREATE_NO_WINDOW);
    let output = powershell
        .args(["-NoProfile", "-NonInteractive", "-Command", command])
        .output()
        .ok()?;
    String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse::<f32>()
        .ok()
}
