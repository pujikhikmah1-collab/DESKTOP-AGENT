use serde::Serialize;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy)]
struct ProcStatSample {
    total: u64,
    idle: u64,
    cores: usize,
}

#[derive(Debug, Clone)]
struct NetSample {
    ts_ms: u128,
    iface: String,
    rx_bytes: u64,
    tx_bytes: u64,
}

pub struct MetricsState {
    last_stat: Mutex<Option<ProcStatSample>>,
    last_cpu_percent: Mutex<Option<f64>>,
    last_net: Mutex<Option<NetSample>>,
    last_net_rates: Mutex<(Option<f64>, Option<f64>)>,
}

impl MetricsState {
    pub fn new() -> Self {
        let initial = read_proc_stat();
        Self {
            last_stat: Mutex::new(initial),
            last_cpu_percent: Mutex::new(None),
            last_net: Mutex::new(None),
            last_net_rates: Mutex::new((None, None)),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CpuMetric {
    pub available: bool,
    pub usage_percent: Option<f64>,
    pub cores: usize,
    pub freq_mhz: Option<u64>,
    pub temp_celsius: Option<f64>,
    pub source: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryMetric {
    pub available: bool,
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub available_bytes: u64,
    pub usage_percent: f64,
    pub swap_total_bytes: u64,
    pub swap_used_bytes: u64,
    pub source: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuMetric {
    pub available: bool,
    pub name: Option<String>,
    pub usage_percent: Option<f64>,
    pub vram_used_bytes: Option<u64>,
    pub vram_total_bytes: Option<u64>,
    pub temp_celsius: Option<f64>,
    pub source: String,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageMetric {
    pub available: bool,
    pub mount_point: &'static str,
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub usage_percent: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkMetric {
    pub available: bool,
    pub interface_name: Option<String>,
    pub rx_bytes_per_sec: Option<f64>,
    pub tx_bytes_per_sec: Option<f64>,
    pub source: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostInfoMetric {
    pub hostname: String,
    pub kernel: String,
    pub uptime_seconds: u64,
    pub load_avg: [f64; 3],
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemMetricsSnapshot {
    pub timestamp_ms: u128,
    pub cpu: CpuMetric,
    pub memory: MemoryMetric,
    pub gpu: GpuMetric,
    pub storage: StorageMetric,
    pub network: NetworkMetric,
    pub host: HostInfoMetric,
}

fn read_proc_stat() -> Option<ProcStatSample> {
    let raw = fs::read_to_string("/proc/stat").ok()?;
    let mut total = 0u64;
    let mut idle = 0u64;
    let mut found_cpu = false;
    let mut cores = 0usize;

    for line in raw.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("cpu ") {
            let nums: Vec<u64> = rest
                .split_whitespace()
                .filter_map(|s| s.parse::<u64>().ok())
                .collect();
            if nums.len() >= 4 {
                idle = nums[3].saturating_add(*nums.get(4).unwrap_or(&0));
                total = nums.iter().copied().sum();
                found_cpu = true;
            }
        } else if trimmed.starts_with("cpu")
            && trimmed
                .as_bytes()
                .get(3)
                .map(|b| b.is_ascii_digit())
                .unwrap_or(false)
        {
            cores += 1;
        }
    }

    if !found_cpu {
        return None;
    }

    Some(ProcStatSample {
        total,
        idle,
        cores: cores.max(1),
    })
}

fn read_cpu_freq_mhz() -> Option<u64> {
    if let Ok(raw) = fs::read_to_string("/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq") {
        if let Ok(khz) = raw.trim().parse::<u64>() {
            if khz > 0 {
                return Some(khz / 1000);
            }
        }
    }
    None
}

fn read_cpu_temp_celsius() -> Option<f64> {
    let entries = fs::read_dir("/sys/class/thermal").ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("thermal_zone") {
            continue;
        }
        let kind = fs::read_to_string(entry.path().join("type"))
            .unwrap_or_default()
            .to_lowercase();
        if kind.contains("x86_pkg_temp")
            || kind.contains("k10temp")
            || kind.contains("coretemp")
            || kind.contains("cpu")
        {
            if let Ok(raw) = fs::read_to_string(entry.path().join("temp")) {
                if let Ok(millic) = raw.trim().parse::<f64>() {
                    if millic > 0.0 {
                        return Some(((millic / 1000.0) * 10.0).round() / 10.0);
                    }
                }
            }
        }
    }
    None
}

fn read_meminfo() -> MemoryMetric {
    let Ok(raw) = fs::read_to_string("/proc/meminfo") else {
        return MemoryMetric {
            available: false,
            total_bytes: 0,
            used_bytes: 0,
            available_bytes: 0,
            usage_percent: 0.0,
            swap_total_bytes: 0,
            swap_used_bytes: 0,
            source: "/proc/meminfo",
        };
    };

    let mut total_kb = 0u64;
    let mut avail_kb: Option<u64> = None;
    let mut free_kb = 0u64;
    let mut buffers_kb = 0u64;
    let mut cached_kb = 0u64;
    let mut swap_total_kb = 0u64;
    let mut swap_free_kb = 0u64;

    for line in raw.lines() {
        let mut parts = line.split_whitespace();
        let Some(key) = parts.next() else { continue };
        let Some(val) = parts.next().and_then(|v| v.parse::<u64>().ok()) else {
            continue;
        };
        match key {
            "MemTotal:" => total_kb = val,
            "MemAvailable:" => avail_kb = Some(val),
            "MemFree:" => free_kb = val,
            "Buffers:" => buffers_kb = val,
            "Cached:" => cached_kb = val,
            "SwapTotal:" => swap_total_kb = val,
            "SwapFree:" => swap_free_kb = val,
            _ => {}
        }
    }

    if total_kb == 0 {
        return MemoryMetric {
            available: false,
            total_bytes: 0,
            used_bytes: 0,
            available_bytes: 0,
            usage_percent: 0.0,
            swap_total_bytes: 0,
            swap_used_bytes: 0,
            source: "/proc/meminfo",
        };
    }

    let eff_avail_kb = avail_kb
        .unwrap_or_else(|| free_kb.saturating_add(buffers_kb).saturating_add(cached_kb))
        .min(total_kb);
    let used_kb = total_kb.saturating_sub(eff_avail_kb);
    let usage_percent = ((used_kb as f64 / total_kb as f64) * 1000.0).round() / 10.0;

    MemoryMetric {
        available: true,
        total_bytes: total_kb * 1024,
        used_bytes: used_kb * 1024,
        available_bytes: eff_avail_kb * 1024,
        usage_percent,
        swap_total_bytes: swap_total_kb * 1024,
        swap_used_bytes: swap_total_kb.saturating_sub(swap_free_kb) * 1024,
        source: "/proc/meminfo",
    }
}

fn read_storage_root() -> StorageMetric {
    if let Ok(out) = Command::new("df")
        .args(["-B1", "--output=size,used", "/"])
        .output()
    {
        if out.status.success() {
            let stdout = String::from_utf8_lossy(&out.stdout);
            if let Some(line) = stdout.lines().nth(1) {
                let cols: Vec<u64> = line
                    .split_whitespace()
                    .filter_map(|s| s.parse::<u64>().ok())
                    .collect();
                if cols.len() >= 2 && cols[0] > 0 {
                    let pct = ((cols[1] as f64 / cols[0] as f64) * 1000.0).round() / 10.0;
                    return StorageMetric {
                        available: true,
                        mount_point: "/",
                        total_bytes: cols[0],
                        used_bytes: cols[1],
                        usage_percent: pct,
                    };
                }
            }
        }
    }
    StorageMetric {
        available: false,
        mount_point: "/",
        total_bytes: 0,
        used_bytes: 0,
        usage_percent: 0.0,
    }
}

fn read_network(state: &MetricsState, now_ms: u128) -> NetworkMetric {
    let Ok(raw) = fs::read_to_string("/proc/net/dev") else {
        return NetworkMetric {
            available: false,
            interface_name: None,
            rx_bytes_per_sec: None,
            tx_bytes_per_sec: None,
            source: "/proc/net/dev",
        };
    };

    let mut best: Option<(String, u64, u64)> = None;
    for line in raw.lines().skip(2) {
        let Some((iface_part, rest)) = line.split_once(':') else {
            continue;
        };
        let iface = iface_part.trim();
        if iface == "lo" || iface.is_empty() {
            continue;
        }
        let cols: Vec<u64> = rest
            .split_whitespace()
            .filter_map(|s| s.parse::<u64>().ok())
            .collect();
        if cols.len() < 9 {
            continue;
        }
        let rx = cols[0];
        let tx = cols[8];
        if best
            .as_ref()
            .map(|(_, brx, btx)| rx.saturating_add(tx) > brx.saturating_add(*btx))
            .unwrap_or(true)
        {
            best = Some((iface.to_string(), rx, tx));
        }
    }

    let Some((iface, rx, tx)) = best else {
        return NetworkMetric {
            available: false,
            interface_name: None,
            rx_bytes_per_sec: None,
            tx_bytes_per_sec: None,
            source: "/proc/net/dev",
        };
    };

    let mut prev_guard = state.last_net.lock().unwrap();
    let mut rate_guard = state.last_net_rates.lock().unwrap();

    if let Some(prev) = prev_guard.as_ref() {
        if prev.iface == iface && now_ms > prev.ts_ms {
            let dt = (now_ms - prev.ts_ms) as f64 / 1000.0;
            let rx_rate = rx.saturating_sub(prev.rx_bytes) as f64 / dt;
            let tx_rate = tx.saturating_sub(prev.tx_bytes) as f64 / dt;
            *rate_guard = (Some(rx_rate), Some(tx_rate));
        }
    }
    *prev_guard = Some(NetSample {
        ts_ms: now_ms,
        iface: iface.clone(),
        rx_bytes: rx,
        tx_bytes: tx,
    });

    NetworkMetric {
        available: true,
        interface_name: Some(iface),
        rx_bytes_per_sec: rate_guard.0,
        tx_bytes_per_sec: rate_guard.1,
        source: "/proc/net/dev",
    }
}

fn read_host_info() -> HostInfoMetric {
    let hostname = fs::read_to_string("/proc/sys/kernel/hostname")
        .unwrap_or_else(|_| "linux".to_string())
        .trim()
        .to_string();
    let kernel = fs::read_to_string("/proc/sys/kernel/osrelease")
        .unwrap_or_else(|_| "unknown".to_string())
        .trim()
        .to_string();
    let uptime_seconds = fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|s| {
            s.split_whitespace()
                .next()
                .and_then(|v| v.parse::<f64>().ok())
        })
        .map(|s| s as u64)
        .unwrap_or(0);
    let load_avg = fs::read_to_string("/proc/loadavg")
        .ok()
        .map(|s| {
            let nums: Vec<f64> = s
                .split_whitespace()
                .take(3)
                .filter_map(|v| v.parse::<f64>().ok())
                .collect();
            [
                *nums.first().unwrap_or(&0.0),
                *nums.get(1).unwrap_or(&0.0),
                *nums.get(2).unwrap_or(&0.0),
            ]
        })
        .unwrap_or([0.0, 0.0, 0.0]);

    HostInfoMetric {
        hostname,
        kernel,
        uptime_seconds,
        load_avg,
    }
}

fn read_gpu_metric() -> GpuMetric {
    if let Ok(entries) = fs::read_dir("/sys/class/drm") {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.starts_with("card") || name.contains('-') {
                continue;
            }
            let dev = entry.path().join("device");
            let busy = fs::read_to_string(dev.join("gpu_busy_percent"))
                .ok()
                .and_then(|s| s.trim().parse::<f64>().ok());
            let vram_used = fs::read_to_string(dev.join("mem_info_vram_used"))
                .ok()
                .and_then(|s| s.trim().parse::<u64>().ok());
            let vram_total = fs::read_to_string(dev.join("mem_info_vram_total"))
                .ok()
                .and_then(|s| s.trim().parse::<u64>().ok());

            if busy.is_some() || vram_total.is_some() {
                let mut temp = None;
                let hwmon_dir = dev.join("hwmon");
                if let Ok(hwmons) = fs::read_dir(hwmon_dir) {
                    for hw in hwmons.flatten() {
                        if let Ok(raw) = fs::read_to_string(hw.path().join("temp1_input")) {
                            if let Ok(mc) = raw.trim().parse::<f64>() {
                                temp = Some(((mc / 1000.0) * 10.0).round() / 10.0);
                                break;
                            }
                        }
                    }
                }
                return GpuMetric {
                    available: true,
                    name: Some(name.to_uppercase()),
                    usage_percent: busy,
                    vram_used_bytes: vram_used,
                    vram_total_bytes: vram_total,
                    temp_celsius: temp,
                    source: format!("/sys/class/drm/{name}/device"),
                    reason: None,
                };
            }
        }
    }

    if Path::new("/usr/bin/nvidia-smi").exists() || Path::new("/bin/nvidia-smi").exists() {
        if let Ok(out) = Command::new("nvidia-smi")
            .args([
                "--query-gpu=name,utilization.gpu,memory.used,memory.total,temperature.gpu",
                "--format=csv,noheader,nounits",
            ])
            .output()
        {
            if out.status.success() {
                let stdout = String::from_utf8_lossy(&out.stdout);
                if let Some(first) = stdout.lines().next() {
                    let cols: Vec<&str> = first.split(',').map(|s| s.trim()).collect();
                    if cols.len() >= 5 {
                        return GpuMetric {
                            available: true,
                            name: Some(cols[0].to_string()),
                            usage_percent: cols[1].parse::<f64>().ok(),
                            vram_used_bytes: cols[2].parse::<u64>().ok().map(|m| m * 1024 * 1024),
                            vram_total_bytes: cols[3].parse::<u64>().ok().map(|m| m * 1024 * 1024),
                            temp_celsius: cols[4].parse::<f64>().ok(),
                            source: "nvidia-smi".to_string(),
                            reason: None,
                        };
                    }
                }
            }
        }
    }

    GpuMetric {
        available: false,
        name: None,
        usage_percent: None,
        vram_used_bytes: None,
        vram_total_bytes: None,
        temp_celsius: None,
        source: "drm/nvml".to_string(),
        reason: Some("Sensor GPU DRM/NVML tidak terdeteksi pada perangkat ini".to_string()),
    }
}

#[tauri::command]
pub fn get_system_metrics(state: tauri::State<'_, MetricsState>) -> SystemMetricsSnapshot {
    collect_system_metrics(state.inner())
}

pub fn snapshot_for_cli() -> SystemMetricsSnapshot {
    let state = MetricsState::new();
    collect_system_metrics(&state)
}

fn collect_system_metrics(state: &MetricsState) -> SystemMetricsSnapshot {
    let curr = read_proc_stat();
    let mut prev_guard = state.last_stat.lock().unwrap();
    let mut pct_guard = state.last_cpu_percent.lock().unwrap();

    if let Some(c) = curr {
        if let Some(p) = *prev_guard {
            let delta_total = c.total.saturating_sub(p.total);
            let delta_idle = c.idle.saturating_sub(p.idle);
            if delta_total > 0 {
                let busy = delta_total.saturating_sub(delta_idle);
                let pct = ((busy as f64 / delta_total as f64) * 1000.0).round() / 10.0;
                *pct_guard = Some(pct.clamp(0.0, 100.0));
            }
        }
        *prev_guard = Some(c);
    }

    let timestamp_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);

    SystemMetricsSnapshot {
        timestamp_ms,
        cpu: CpuMetric {
            available: curr.is_some(),
            usage_percent: *pct_guard,
            cores: curr.map(|c| c.cores).unwrap_or(1),
            freq_mhz: read_cpu_freq_mhz(),
            temp_celsius: read_cpu_temp_celsius(),
            source: "/proc/stat",
        },
        memory: read_meminfo(),
        gpu: read_gpu_metric(),
        storage: read_storage_root(),
        network: read_network(state, timestamp_ms),
        host: read_host_info(),
    }
}
