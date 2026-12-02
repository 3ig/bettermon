//! System sampling. Reads /proc, /sys and NVML directly so that every tick is
//! cheap and we get the breakdowns (user/system CPU, cache vs. app memory)
//! that make the popup informative.

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::Instant;

use nvml_wrapper::Nvml;
use nvml_wrapper::enum_wrappers::device::{Clock, TemperatureSensor};
use sysinfo::{Disks, Networks, ProcessRefreshKind, ProcessesToUpdate, System};

#[derive(Debug, Clone, Default)]
pub struct CpuSnap {
    pub model: String,
    /// Fractions in 0..=1.
    pub total: f32,
    pub user: f32,
    pub system: f32,
    pub iowait: f32,
    pub cores: Vec<f32>,
    pub freq_mhz: f32,
    pub max_freq_mhz: f32,
    pub load: (f64, f64, f64),
    pub temp: Option<f32>,
    pub physical_cores: usize,
}

#[derive(Debug, Clone, Default)]
pub struct MemSnap {
    pub total: u64,
    /// Memory used by applications (not reclaimable).
    pub app: u64,
    /// Page cache + buffers + reclaimable slab.
    pub cache: u64,
    pub free: u64,
    pub available: u64,
    pub swap_total: u64,
    pub swap_used: u64,
}

impl MemSnap {
    pub fn pressure(&self) -> f32 {
        if self.total == 0 {
            return 0.0;
        }
        (self.total.saturating_sub(self.available)) as f32 / self.total as f32
    }
}

#[derive(Debug, Clone, Default)]
pub struct GpuSnap {
    pub name: String,
    pub util: f32,
    pub mem_util: f32,
    pub vram_used: u64,
    pub vram_total: u64,
    pub temp: Option<f32>,
    pub power_w: Option<f32>,
    pub power_limit_w: Option<f32>,
    pub clock_mhz: Option<u32>,
    pub max_clock_mhz: Option<u32>,
    pub mem_clock_mhz: Option<u32>,
    pub fan_pct: Option<u32>,
    pub encoder: Option<f32>,
}

#[derive(Debug, Clone, Default)]
pub struct NetSnap {
    pub iface: String,
    pub rx_bps: f64,
    pub tx_bps: f64,
    pub rx_total: u64,
    pub tx_total: u64,
    pub ipv4: Option<String>,
    pub ipv6: Option<String>,
    pub mac: Option<String>,
    pub link_mbps: Option<u32>,
}

#[derive(Debug, Clone, Default)]
pub struct Volume {
    pub name: String,
    pub mount: String,
    pub fs: String,
    pub total: u64,
    pub available: u64,
    pub removable: bool,
}

#[derive(Debug, Clone, Default)]
pub struct DiskSnap {
    pub read_bps: f64,
    pub write_bps: f64,
    pub volumes: Vec<Volume>,
}

#[derive(Debug, Clone)]
pub struct TempReading {
    pub label: String,
    pub group: String,
    pub value: f32,
    pub high: Option<f32>,
    pub crit: Option<f32>,
}

#[derive(Debug, Clone)]
pub struct FanReading {
    pub label: String,
    pub rpm: Option<u32>,
    pub pct: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct ProcInfo {
    pub name: String,
    #[allow(dead_code)]
    pub pid: u32,
    /// Fraction of the whole machine (0..=1).
    pub cpu: f32,
    pub mem: u64,
}

#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub cpu: CpuSnap,
    pub mem: MemSnap,
    pub gpu: Option<GpuSnap>,
    pub net: NetSnap,
    pub disk: DiskSnap,
    pub temps: Vec<TempReading>,
    pub fans: Vec<FanReading>,
    pub procs: Vec<ProcInfo>,
    pub uptime_secs: u64,
    pub hostname: String,
    pub os: String,
    pub kernel: String,
}

#[derive(Clone, Copy, Default)]
struct CpuTimes {
    user: u64,
    system: u64,
    idle: u64,
    iowait: u64,
    total: u64,
}

pub struct Sampler {
    prev_cpu: Vec<CpuTimes>,
    prev_net: Option<(u64, u64)>,
    prev_disk: Option<(u64, u64)>,
    last: Instant,
    nvml: Option<Nvml>,
    sys: Option<System>,
    disks: Option<Disks>,
    networks: Option<Networks>,
    ticks: u64,
    static_info: (String, String, String, String, usize),
    cached_volumes: Vec<Volume>,
    cached_addr: (Option<String>, Option<String>, Option<String>),
    cached_procs: Vec<ProcInfo>,
}

impl Sampler {
    pub fn new() -> Self {
        let model = read_cpu_model();
        let hostname = System::host_name().unwrap_or_default();
        let os = System::long_os_version()
            .or_else(|_| System::name())
            .unwrap_or_default();
        let kernel = System::kernel_version().unwrap_or_default();
        let phys = System::physical_core_count().unwrap_or(0);
        let mut s = Self {
            prev_cpu: Vec::new(),
            prev_net: None,
            prev_disk: None,
            last: Instant::now(),
            nvml: Nvml::init().ok(),
            sys: System::new().ok(),
            disks: Disks::new_with_refreshed_list().ok(),
            networks: Networks::new_with_refreshed_list().ok(),
            ticks: 0,
            static_info: (model, hostname, os, kernel, phys),
            cached_volumes: Vec::new(),
            cached_addr: (None, None, None),
            cached_procs: Vec::new(),
        };
        // Prime the delta counters so the first real sample is meaningful.
        let _ = s.sample(false);
        s
    }

    /// Take one sample. `want_procs` refreshes the (more expensive) process list.
    pub fn sample(&mut self, want_procs: bool) -> Snapshot {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f64().max(0.05);
        self.last = now;
        self.ticks += 1;

        let mut snap = Snapshot {
            hostname: self.static_info.1.clone(),
            os: self.static_info.2.clone(),
            kernel: self.static_info.3.clone(),
            uptime_secs: System::uptime().unwrap_or(0),
            ..Default::default()
        };

        // ---- CPU ----
        let times = read_cpu_times();
        let mut cpu = CpuSnap {
            model: self.static_info.0.clone(),
            physical_cores: self.static_info.4,
            ..Default::default()
        };
        if self.prev_cpu.len() == times.len() && !times.is_empty() {
            for (i, (a, b)) in self.prev_cpu.iter().zip(times.iter()).enumerate() {
                let dtot = b.total.saturating_sub(a.total).max(1) as f32;
                let du = b.user.saturating_sub(a.user) as f32 / dtot;
                let ds = b.system.saturating_sub(a.system) as f32 / dtot;
                let di = b.idle.saturating_sub(a.idle) as f32 / dtot;
                let dw = b.iowait.saturating_sub(a.iowait) as f32 / dtot;
                let busy = (1.0 - di - dw).clamp(0.0, 1.0);
                if i == 0 {
                    cpu.total = busy;
                    cpu.user = du.clamp(0.0, 1.0);
                    cpu.system = ds.clamp(0.0, 1.0);
                    cpu.iowait = dw.clamp(0.0, 1.0);
                } else {
                    cpu.cores.push(busy);
                }
            }
        }
        self.prev_cpu = times;
        let (f, fmax) = read_cpu_freq();
        cpu.freq_mhz = f;
        cpu.max_freq_mhz = fmax;
        if let Ok(l) = System::load_average() {
            cpu.load = (l.one, l.five, l.fifteen);
        }

        // ---- Sensors (hwmon) ----
        let (temps, fans) = read_hwmon();
        cpu.temp = temps
            .iter()
            .find(|t| t.group == "CPU")
            .map(|t| t.value);
        snap.temps = temps;
        snap.fans = fans;
        snap.cpu = cpu;

        // ---- Memory ----
        snap.mem = read_meminfo();

        // ---- GPU ----
        if let Some(nvml) = &self.nvml {
            if let Ok(dev) = nvml.device_by_index(0) {
                let mut g = GpuSnap {
                    name: dev.name().unwrap_or_else(|_| "GPU".into()),
                    ..Default::default()
                };
                if let Ok(u) = dev.utilization_rates() {
                    g.util = u.gpu as f32 / 100.0;
                    g.mem_util = u.memory as f32 / 100.0;
                }
                if let Ok(m) = dev.memory_info() {
                    g.vram_used = m.used;
                    g.vram_total = m.total;
                }
                g.temp = dev.temperature(TemperatureSensor::Gpu).ok().map(|t| t as f32);
                g.power_w = dev.power_usage().ok().map(|p| p as f32 / 1000.0);
                g.power_limit_w = dev.enforced_power_limit().ok().map(|p| p as f32 / 1000.0);
                g.clock_mhz = dev.clock_info(Clock::Graphics).ok();
                g.max_clock_mhz = dev.max_clock_info(Clock::Graphics).ok();
                g.mem_clock_mhz = dev.clock_info(Clock::Memory).ok();
                g.fan_pct = dev.fan_speed(0).ok();
                g.encoder = dev
                    .encoder_utilization()
                    .ok()
                    .map(|e| e.utilization as f32 / 100.0);
                if let Some(t) = g.temp {
                    snap.temps.push(TempReading {
                        label: "GPU Core".into(),
                        group: "GPU".into(),
                        value: t,
                        high: Some(83.0),
                        crit: Some(90.0),
                    });
                }
                if let Some(p) = g.fan_pct {
                    snap.fans.push(FanReading {
                        label: "GPU Fan".into(),
                        rpm: None,
                        pct: Some(p),
                    });
                }
                snap.gpu = Some(g);
            }
        }

        // ---- Network ----
        let iface = default_iface();
        let (rx, tx) = read_net_bytes();
        let mut net = NetSnap {
            iface: iface.clone().unwrap_or_else(|| "—".into()),
            rx_total: rx,
            tx_total: tx,
            ..Default::default()
        };
        if let Some((prx, ptx)) = self.prev_net {
            net.rx_bps = rx.saturating_sub(prx) as f64 / dt;
            net.tx_bps = tx.saturating_sub(ptx) as f64 / dt;
        }
        self.prev_net = Some((rx, tx));
        if let Some(ifn) = &iface {
            net.link_mbps = fs::read_to_string(format!("/sys/class/net/{ifn}/speed"))
                .ok()
                .and_then(|s| s.trim().parse::<i64>().ok())
                .filter(|v| *v > 0)
                .map(|v| v as u32);
        }
        if self.ticks % 10 == 1 {
            self.cached_addr = (None, None, None);
            if let (Some(nets), Some(ifn)) = (&mut self.networks, &iface) {
                nets.refresh(true);
                if let Some(data) = nets.get(std::ffi::OsStr::new(ifn)) {
                    for ip in data.ip_networks() {
                        match ip.addr {
                            std::net::IpAddr::V4(a) if self.cached_addr.0.is_none() => {
                                self.cached_addr.0 = Some(a.to_string())
                            }
                            std::net::IpAddr::V6(a)
                                if self.cached_addr.1.is_none()
                                    && (a.segments()[0] & 0xffc0) != 0xfe80 =>
                            {
                                self.cached_addr.1 = Some(a.to_string())
                            }
                            _ => {}
                        }
                    }
                    self.cached_addr.2 = Some(data.mac_address().to_string());
                }
            }
        }
        net.ipv4 = self.cached_addr.0.clone();
        net.ipv6 = self.cached_addr.1.clone();
        net.mac = self.cached_addr.2.clone();
        snap.net = net;

        // ---- Disks ----
        let (rd, wr) = read_disk_bytes();
        let mut disk = DiskSnap::default();
        if let Some((prd, pwr)) = self.prev_disk {
            disk.read_bps = rd.saturating_sub(prd) as f64 / dt;
            disk.write_bps = wr.saturating_sub(pwr) as f64 / dt;
        }
        self.prev_disk = Some((rd, wr));
        if self.ticks % 10 == 1 || self.cached_volumes.is_empty() {
            if let Some(disks) = &mut self.disks {
                disks.refresh(true);
                self.cached_volumes = collect_volumes(disks);
            }
        }
        disk.volumes = self.cached_volumes.clone();
        snap.disk = disk;

        // ---- Processes ----
        if want_procs {
            if let Some(sys) = &mut self.sys {
                sys.refresh_processes_specifics(
                    ProcessesToUpdate::All,
                    true,
                    ProcessRefreshKind::nothing().with_cpu().with_memory(),
                );
                let ncpu = snap.cpu.cores.len().max(1) as f32;
                // Merge threads/instances that share a name (like iStat does for apps).
                let mut by_name: HashMap<String, ProcInfo> = HashMap::new();
                for (pid, p) in sys.processes() {
                    if p.thread_kind().is_some() {
                        continue;
                    }
                    let name = p.name().to_string_lossy().to_string();
                    let e = by_name.entry(name.clone()).or_insert(ProcInfo {
                        name,
                        pid: pid.as_u32(),
                        cpu: 0.0,
                        mem: 0,
                    });
                    e.cpu += p.cpu_usage() / 100.0 / ncpu;
                    e.mem += p.memory();
                }
                self.cached_procs = by_name.into_values().collect();
            }
        }
        snap.procs = self.cached_procs.clone();

        snap
    }
}

fn read_cpu_model() -> String {
    let s = fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    s.lines()
        .find(|l| l.starts_with("model name"))
        .and_then(|l| l.split(':').nth(1))
        .map(|s| {
            s.trim()
                .replace("(R)", "")
                .replace("(TM)", "")
                .replace(" Processor", "")
                .replace(" CPU", "")
                .split(" @ ")
                .next()
                .unwrap_or("")
                .trim()
                .to_string()
        })
        .unwrap_or_else(|| "CPU".into())
}

fn read_cpu_times() -> Vec<CpuTimes> {
    let s = fs::read_to_string("/proc/stat").unwrap_or_default();
    s.lines()
        .filter(|l| l.starts_with("cpu"))
        .map(|l| {
            let v: Vec<u64> = l
                .split_whitespace()
                .skip(1)
                .filter_map(|x| x.parse().ok())
                .collect();
            let g = |i: usize| v.get(i).copied().unwrap_or(0);
            // user nice system idle iowait irq softirq steal
            let user = g(0) + g(1);
            let system = g(2) + g(5) + g(6) + g(7);
            let idle = g(3);
            let iowait = g(4);
            CpuTimes {
                user,
                system,
                idle,
                iowait,
                total: user + system + idle + iowait,
            }
        })
        .collect()
}

fn read_cpu_freq() -> (f32, f32) {
    let mut sum = 0.0;
    let mut n = 0.0;
    let mut max = 0.0f32;
    if let Ok(rd) = fs::read_dir("/sys/devices/system/cpu/cpufreq") {
        for e in rd.flatten() {
            let p = e.path();
            if let Some(v) = read_num(&p.join("scaling_cur_freq")) {
                sum += v as f32 / 1000.0;
                n += 1.0;
            }
            if let Some(v) = read_num(&p.join("cpuinfo_max_freq")) {
                max = max.max(v as f32 / 1000.0);
            }
        }
    }
    (if n > 0.0 { sum / n } else { 0.0 }, max)
}

fn read_num(p: &Path) -> Option<i64> {
    fs::read_to_string(p).ok()?.trim().parse().ok()
}

fn read_meminfo() -> MemSnap {
    let s = fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let mut m: HashMap<&str, u64> = HashMap::new();
    for l in s.lines() {
        let mut it = l.split_whitespace();
        if let (Some(k), Some(v)) = (it.next(), it.next()) {
            if let Ok(v) = v.parse::<u64>() {
                m.insert(k.trim_end_matches(':'), v * 1024);
            }
        }
    }
    let g = |k: &str| m.get(k).copied().unwrap_or(0);
    let total = g("MemTotal");
    let free = g("MemFree");
    let cache = (g("Buffers") + g("Cached") + g("SReclaimable")).saturating_sub(g("Shmem"));
    MemSnap {
        total,
        app: total.saturating_sub(free).saturating_sub(cache),
        cache,
        free,
        available: g("MemAvailable"),
        swap_total: g("SwapTotal"),
        swap_used: g("SwapTotal").saturating_sub(g("SwapFree")),
    }
}

fn is_virtual_iface(name: &str) -> bool {
    name == "lo"
        || ["docker", "br-", "veth", "virbr", "vnet", "tun", "tap", "wg", "zt", "tailscale"]
            .iter()
            .any(|p| name.starts_with(p))
}

fn read_net_bytes() -> (u64, u64) {
    let s = fs::read_to_string("/proc/net/dev").unwrap_or_default();
    let mut rx = 0;
    let mut tx = 0;
    for l in s.lines().skip(2) {
        let Some((name, rest)) = l.split_once(':') else { continue };
        if is_virtual_iface(name.trim()) {
            continue;
        }
        let v: Vec<u64> = rest.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        rx += v.first().copied().unwrap_or(0);
        tx += v.get(8).copied().unwrap_or(0);
    }
    (rx, tx)
}

fn default_iface() -> Option<String> {
    let s = fs::read_to_string("/proc/net/route").ok()?;
    s.lines()
        .skip(1)
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            (f.len() > 6 && f[1] == "00000000").then(|| (f[0].to_string(), f[6].parse::<u32>().unwrap_or(0)))
        })
        .min_by_key(|(_, metric)| *metric)
        .map(|(n, _)| n)
}

fn is_whole_disk(name: &str) -> bool {
    let digits_after = |prefix: &str| {
        name.strip_prefix(prefix)
            .is_some_and(|r| !r.is_empty())
    };
    if let Some(r) = name.strip_prefix("nvme") {
        // nvme0n1 but not nvme0n1p1
        return r.contains('n') && !r.contains('p');
    }
    if let Some(r) = name.strip_prefix("mmcblk") {
        return !r.contains('p');
    }
    for p in ["sd", "vd", "hd", "xvd"] {
        if let Some(r) = name.strip_prefix(p) {
            return !r.is_empty() && r.chars().all(|c| c.is_ascii_lowercase());
        }
    }
    let _ = digits_after;
    false
}

fn read_disk_bytes() -> (u64, u64) {
    let s = fs::read_to_string("/proc/diskstats").unwrap_or_default();
    let mut rd = 0;
    let mut wr = 0;
    for l in s.lines() {
        let f: Vec<&str> = l.split_whitespace().collect();
        if f.len() < 10 || !is_whole_disk(f[2]) {
            continue;
        }
        rd += f[5].parse::<u64>().unwrap_or(0) * 512;
        wr += f[9].parse::<u64>().unwrap_or(0) * 512;
    }
    (rd, wr)
}

fn collect_volumes(disks: &Disks) -> Vec<Volume> {
    // btrfs subvolumes show up as several mounts of the same device: keep the
    // shortest mount path for each device.
    let mut by_dev: HashMap<String, Volume> = HashMap::new();
    for d in disks.iter() {
        let mount = d.mount_point().to_string_lossy().to_string();
        let fs = d.file_system().to_string_lossy().to_string();
        if mount.starts_with("/boot")
            || mount.starts_with("/efi")
            || mount.starts_with("/snap")
            || mount.starts_with("/var/lib/docker")
            || d.total_space() == 0
            || fs == "squashfs"
            || fs == "overlay"
        {
            continue;
        }
        let dev = d.name().to_string_lossy().to_string();
        let name = match mount.as_str() {
            "/" => "System".to_string(),
            "/home" => "Home".to_string(),
            m => Path::new(m)
                .file_name()
                .map(|f| f.to_string_lossy().to_string())
                .unwrap_or_else(|| m.to_string()),
        };
        let v = Volume {
            name,
            mount: mount.clone(),
            fs,
            total: d.total_space(),
            available: d.available_space(),
            removable: d.is_removable(),
        };
        match by_dev.get(&dev) {
            Some(existing) if existing.mount.len() <= mount.len() => {}
            _ => {
                by_dev.insert(dev, v);
            }
        }
    }
    let mut v: Vec<Volume> = by_dev.into_values().collect();
    v.sort_by(|a, b| (a.mount != "/", a.mount.clone()).cmp(&(b.mount != "/", b.mount.clone())));
    v
}

fn read_hwmon() -> (Vec<TempReading>, Vec<FanReading>) {
    let mut temps = Vec::new();
    let mut fans = Vec::new();
    let Ok(rd) = fs::read_dir("/sys/class/hwmon") else {
        return (temps, fans);
    };
    let mut dirs: Vec<_> = rd.flatten().map(|e| e.path()).collect();
    dirs.sort();
    let mut nvme_idx = 0;
    for dir in dirs {
        let chip = fs::read_to_string(dir.join("name")).unwrap_or_default().trim().to_string();
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        let mut files: Vec<String> = entries
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        files.sort();
        for f in &files {
            if let Some(idx) = f.strip_prefix("temp").and_then(|r| r.strip_suffix("_input")) {
                let Some(raw) = read_num(&dir.join(f)) else { continue };
                let value = raw as f32 / 1000.0;
                if !(-40.0..=150.0).contains(&value) {
                    continue;
                }
                let raw_label = fs::read_to_string(dir.join(format!("temp{idx}_label")))
                    .map(|s| s.trim().to_string())
                    .unwrap_or_else(|_| format!("temp{idx}"));
                let high = read_num(&dir.join(format!("temp{idx}_max")))
                    .map(|v| v as f32 / 1000.0)
                    .filter(|v| *v > 0.0 && *v < 150.0);
                let crit = read_num(&dir.join(format!("temp{idx}_crit")))
                    .map(|v| v as f32 / 1000.0)
                    .filter(|v| *v > 0.0 && *v < 150.0);
                let (group, label) = match chip.as_str() {
                    "k10temp" | "zenpower" => {
                        let l = match raw_label.as_str() {
                            "Tctl" | "Tdie" => "CPU Package".to_string(),
                            l if l.starts_with("Tccd") => format!("CPU CCD {}", &l[4..]),
                            l => format!("CPU {l}"),
                        };
                        ("CPU", l)
                    }
                    "coretemp" => ("CPU", raw_label.replace("Package id 0", "CPU Package")),
                    "nvme" => {
                        if raw_label != "Composite" {
                            continue;
                        }
                        let model = fs::read_to_string(dir.join("device/model"))
                            .map(|s| s.trim().to_string())
                            .unwrap_or_default();
                        nvme_idx += 1;
                        let l = if model.is_empty() {
                            format!("NVMe SSD {nvme_idx}")
                        } else {
                            model
                        };
                        ("Storage", l)
                    }
                    "drivetemp" => ("Storage", "Hard Drive".to_string()),
                    "amdgpu" => ("GPU", format!("GPU {raw_label}")),
                    "acpitz" => ("System", "ACPI Thermal Zone".to_string()),
                    c if c.starts_with("nct") || c.starts_with("it8") => ("Motherboard", raw_label),
                    c if c.contains("wifi") || c.starts_with("iwl") || c.starts_with("mt7") => {
                        ("Network", "Wi-Fi".to_string())
                    }
                    c => ("Other", format!("{c} {raw_label}")),
                };
                temps.push(TempReading {
                    label,
                    group: group.to_string(),
                    value,
                    high,
                    crit,
                });
            }
            if let Some(idx) = f.strip_prefix("fan").and_then(|r| r.strip_suffix("_input")) {
                let rpm = read_num(&dir.join(f)).map(|v| v as u32);
                let label = fs::read_to_string(dir.join(format!("fan{idx}_label")))
                    .map(|s| s.trim().to_string())
                    .unwrap_or_else(|_| format!("Fan {idx}"));
                if rpm.is_some_and(|r| r > 0) {
                    fans.push(FanReading { label, rpm, pct: None });
                }
            }
        }
    }
    (temps, fans)
}

// ---------- formatting helpers ----------

pub fn fmt_bytes(b: u64) -> String {
    const U: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
    let mut v = b as f64;
    let mut i = 0;
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{} {}", b, U[0])
    } else if v >= 100.0 {
        format!("{:.0} {}", v, U[i])
    } else if v >= 10.0 {
        format!("{:.1} {}", v, U[i])
    } else {
        format!("{:.2} {}", v, U[i])
    }
}

pub fn fmt_rate(bps: f64) -> String {
    const U: [&str; 5] = ["B/s", "KB/s", "MB/s", "GB/s", "TB/s"];
    let mut v = bps;
    let mut i = 0;
    while v >= 1000.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{:.0} {}", v, U[0])
    } else if v >= 100.0 {
        format!("{:.0} {}", v, U[i])
    } else if v >= 10.0 {
        format!("{:.1} {}", v, U[i])
    } else {
        format!("{:.2} {}", v, U[i])
    }
}

/// Compact form for the panel: always ~5 characters.
pub fn fmt_rate_short(bps: f64) -> String {
    const U: [&str; 5] = ["B", "K", "M", "G", "T"];
    let mut v = bps;
    let mut i = 0;
    while v >= 1000.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if v >= 10.0 || i == 0 {
        format!("{:.0}{}", v, U[i])
    } else {
        format!("{:.1}{}", v, U[i])
    }
}

pub fn fmt_uptime(s: u64) -> String {
    let d = s / 86400;
    let h = (s % 86400) / 3600;
    let m = (s % 3600) / 60;
    if d > 0 {
        format!("{d}d {h}h {m}m")
    } else if h > 0 {
        format!("{h}h {m}m")
    } else {
        format!("{m}m")
    }
}
