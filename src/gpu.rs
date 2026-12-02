//! GPU sampling for every vendor.
//!
//! * NVIDIA: NVML (proprietary driver). Without NVML (nouveau) the card is
//!   still listed with whatever hwmon offers.
//! * AMD: amdgpu sysfs (`gpu_busy_percent`, `mem_info_vram_*`, hwmon power,
//!   temperature, fan, clocks).
//! * Intel: i915/xe sysfs. There is no "busy %" file, so utilization is
//!   derived from RC6/idle residency (time the GPU spent idle), the same
//!   approach intel_gpu_top falls back to.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use nvml_wrapper::Nvml;
use nvml_wrapper::enum_wrappers::device::{Clock, TemperatureSensor};

use crate::sys;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vendor {
    Nvidia,
    Amd,
    Intel,
    Other,
}

#[derive(Debug, Clone, Default)]
pub struct GpuSnap {
    /// Stable identifier (PCI address) used to remember the user's choice.
    pub id: String,
    pub name: String,
    pub vendor: Option<Vendor>,
    /// Integrated GPUs share system memory (no VRAM stats).
    pub integrated: bool,
    /// Utilization 0..=1, if the driver exposes it.
    pub util: Option<f32>,
    pub mem_util: Option<f32>,
    pub vram_used: u64,
    pub vram_total: u64,
    pub temp: Option<f32>,
    pub power_w: Option<f32>,
    pub power_limit_w: Option<f32>,
    pub clock_mhz: Option<u32>,
    pub max_clock_mhz: Option<u32>,
    pub mem_clock_mhz: Option<u32>,
    pub fan_pct: Option<u32>,
    pub fan_rpm: Option<u32>,
    pub encoder: Option<f32>,
}

impl GpuSnap {
    pub fn util_or_zero(&self) -> f32 {
        self.util.unwrap_or(0.0)
    }
    pub fn vram_frac(&self) -> Option<f32> {
        (self.vram_total > 0).then(|| self.vram_used as f32 / self.vram_total as f32)
    }
}

#[derive(Debug)]
enum Source {
    Nvml {
        index: u32,
        #[allow(dead_code)]
        pci: String,
    },
    Amd { dev: PathBuf, hwmon: Option<PathBuf> },
    Intel { card: PathBuf, dev: PathBuf, hwmon: Option<PathBuf>, idle: Option<PathBuf>, last: Option<(Instant, u64)> },
    /// Known card with no usable stats beyond hwmon (e.g. nouveau).
    Basic { hwmon: Option<PathBuf> },
}

#[derive(Debug)]
struct Card {
    id: String,
    name: String,
    vendor: Vendor,
    integrated: bool,
    src: Source,
}

pub struct Gpus {
    nvml: Option<Nvml>,
    cards: Vec<Card>,
}

fn hex_u16(p: &Path) -> Option<u16> {
    u16::from_str_radix(sys::read(p)?.trim_start_matches("0x"), 16).ok()
}

/// Intel idle-residency counter (ms the GPU spent in RC6 / gt-idle).
fn intel_idle_file(card: &Path, dev: &Path) -> Option<PathBuf> {
    let candidates = [
        card.join("gt/gt0/rc6_residency_ms"),
        card.join("power/rc6_residency_ms"),
        dev.join("tile0/gt0/gtidle/idle_residency_ms"),
    ];
    candidates.into_iter().find(|p| p.exists())
}

impl Gpus {
    pub fn discover() -> Self {
        let nvml = if sys::path("/").as_os_str() == "/" { Nvml::init().ok() } else { None };
        let mut cards: Vec<Card> = Vec::new();

        // NVIDIA cards through NVML.
        let mut nvml_pci: Vec<String> = Vec::new();
        if let Some(n) = &nvml {
            for index in 0..n.device_count().unwrap_or(0) {
                let Ok(d) = n.device_by_index(index) else { continue };
                let pci = d.pci_info().map(|p| p.bus_id.to_lowercase()).unwrap_or_else(|_| format!("nvml{index}"));
                // NVML bus ids look like "00000000:07:00.0"; sysfs uses "0000:07:00.0".
                let short = if pci.len() > 12 { pci[pci.len() - 12..].to_string() } else { pci.clone() };
                nvml_pci.push(short.clone());
                cards.push(Card {
                    id: short.clone(),
                    name: d.name().unwrap_or_else(|_| "NVIDIA GPU".into()),
                    vendor: Vendor::Nvidia,
                    integrated: false,
                    src: Source::Nvml { index, pci: short },
                });
            }
        }

        // Everything else through DRM sysfs.
        for card in sys::list(sys::path("/sys/class/drm")) {
            let Some(fname) = card.file_name().map(|f| f.to_string_lossy().to_string()) else { continue };
            if !fname.starts_with("card") || fname.contains('-') {
                continue; // connectors like card1-DP-1
            }
            let dev = card.join("device");
            let Some(vendor_id) = hex_u16(&dev.join("vendor")) else { continue };
            let device_id = hex_u16(&dev.join("device")).unwrap_or(0);
            let pci = std::fs::canonicalize(&dev)
                .ok()
                .and_then(|p| p.file_name().map(|f| f.to_string_lossy().to_lowercase()))
                .unwrap_or_else(|| fname.clone());
            if cards.iter().any(|c| c.id == pci) || nvml_pci.iter().any(|p| pci.ends_with(p.as_str()) || p.ends_with(pci.as_str())) {
                continue;
            }
            let driver = std::fs::read_link(dev.join("driver"))
                .ok()
                .and_then(|p| p.file_name().map(|f| f.to_string_lossy().to_string()))
                .unwrap_or_default();
            let hwmon = sys::hwmon_of(&dev);
            let marketing = sys::pci_name(vendor_id, device_id);
            let (vendor, src, prefix) = match vendor_id {
                0x1002 if dev.join("gpu_busy_percent").exists() || driver == "amdgpu" => {
                    (Vendor::Amd, Source::Amd { dev: dev.clone(), hwmon }, "AMD")
                }
                0x8086 => {
                    let idle = intel_idle_file(&card, &dev);
                    (Vendor::Intel, Source::Intel { card: card.clone(), dev: dev.clone(), hwmon, idle, last: None }, "Intel")
                }
                0x10de => (Vendor::Nvidia, Source::Basic { hwmon }, "NVIDIA"),
                _ => (Vendor::Other, Source::Basic { hwmon }, "GPU"),
            };
            let name = match marketing {
                Some(m) if m.to_lowercase().starts_with(&prefix.to_lowercase()) => m,
                Some(m) => format!("{prefix} {m}"),
                None => format!("{prefix} GPU"),
            };
            // AMD APUs report a small "VRAM" carve-out (<= 2 GiB).
            let integrated = match vendor {
                // iGPUs sit on PCI bus 0 (0000:00:02.0); Arc cards don't.
                Vendor::Intel => pci.split(':').nth(1).is_some_and(|bus| bus == "00"),
                Vendor::Amd => sys::unum(dev.join("mem_info_vram_total")).is_some_and(|v| v <= 2 << 30),
                _ => false,
            };
            cards.push(Card { id: pci, name, vendor, integrated, src });
        }

        // Discrete before integrated so the default is the "real" GPU.
        cards.sort_by_key(|c| c.integrated);
        Gpus { nvml, cards }
    }


    /// Sample every GPU. `want_procs` also returns per-app VRAM (NVIDIA only).
    pub fn sample(&mut self, want_procs: bool) -> (Vec<GpuSnap>, Option<Vec<(String, u64)>>) {
        let mut out = Vec::with_capacity(self.cards.len());
        let mut procs = None;
        for card in &mut self.cards {
            let mut g = GpuSnap {
                id: card.id.clone(),
                name: card.name.clone(),
                vendor: Some(card.vendor),
                integrated: card.integrated,
                ..Default::default()
            };
            match &mut card.src {
                Source::Nvml { index, .. } => {
                    if let Some(dev) = self.nvml.as_ref().and_then(|n| n.device_by_index(*index).ok()) {
                        if let Ok(u) = dev.utilization_rates() {
                            g.util = Some(u.gpu as f32 / 100.0);
                            g.mem_util = Some(u.memory as f32 / 100.0);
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
                        g.encoder = dev.encoder_utilization().ok().map(|e| e.utilization as f32 / 100.0);
                        if want_procs && procs.is_none() {
                            procs = Some(nvml_procs(&dev));
                        }
                    }
                }
                Source::Amd { dev, hwmon } => {
                    g.util = sys::num(dev.join("gpu_busy_percent")).map(|v| v as f32 / 100.0);
                    g.mem_util = sys::num(dev.join("mem_busy_percent")).map(|v| v as f32 / 100.0);
                    g.vram_used = sys::unum(dev.join("mem_info_vram_used")).unwrap_or(0);
                    g.vram_total = sys::unum(dev.join("mem_info_vram_total")).unwrap_or(0);
                    if card.integrated {
                        // APU carve-out isn't meaningful as "VRAM".
                        g.vram_total = 0;
                    }
                    let (cur, max) = dpm_clock(&dev.join("pp_dpm_sclk"));
                    g.clock_mhz = cur;
                    g.max_clock_mhz = max;
                    g.mem_clock_mhz = dpm_clock(&dev.join("pp_dpm_mclk")).0;
                    if let Some(h) = hwmon {
                        read_hwmon_gpu(h, &mut g);
                        if g.clock_mhz.is_none() {
                            g.clock_mhz = sys::unum(h.join("freq1_input")).map(|hz| (hz / 1_000_000) as u32);
                        }
                    }
                }
                Source::Intel { card: c, dev, hwmon, idle, last } => {
                    g.clock_mhz = first_num(&[
                        c.join("gt_act_freq_mhz"),
                        c.join("gt_cur_freq_mhz"),
                        dev.join("tile0/gt0/freq0/act_freq"),
                        dev.join("tile0/gt0/freq0/cur_freq"),
                    ])
                    .map(|v| v as u32);
                    g.max_clock_mhz = first_num(&[c.join("gt_RP0_freq_mhz"), c.join("gt_max_freq_mhz"), dev.join("tile0/gt0/freq0/rp0_freq")])
                        .map(|v| v as u32);
                    if let Some(f) = idle {
                        if let Some(ms) = sys::unum(&*f) {
                            let now = Instant::now();
                            if let Some((t0, ms0)) = *last {
                                let dt = now.duration_since(t0).as_secs_f64() * 1000.0;
                                if dt > 50.0 {
                                    let idle_frac = (ms.saturating_sub(ms0) as f64 / dt).clamp(0.0, 1.0);
                                    g.util = Some((1.0 - idle_frac) as f32);
                                }
                            }
                            *last = Some((now, ms));
                        }
                    }
                    if let Some(h) = hwmon {
                        read_hwmon_gpu(h, &mut g);
                    }
                }
                Source::Basic { hwmon, .. } => {
                    if let Some(h) = hwmon {
                        read_hwmon_gpu(h, &mut g);
                    }
                }
            }
            out.push(g);
        }
        (out, procs)
    }
}

fn first_num(paths: &[PathBuf]) -> Option<i64> {
    paths.iter().find_map(sys::num)
}

/// Parse amdgpu `pp_dpm_*` ("0: 500Mhz\n1: 2500Mhz *") -> (current, max).
fn dpm_clock(p: &Path) -> (Option<u32>, Option<u32>) {
    let Some(s) = sys::read(p) else { return (None, None) };
    let mut cur = None;
    let mut max = None;
    for line in s.lines() {
        let mhz = line
            .split_whitespace()
            .find(|w| w.to_lowercase().ends_with("mhz"))
            .and_then(|w| w[..w.len() - 3].parse::<u32>().ok());
        if let Some(v) = mhz {
            max = Some(max.map_or(v, |m: u32| m.max(v)));
            if line.trim_end().ends_with('*') {
                cur = Some(v);
            }
        }
    }
    (cur, max)
}

/// Temperature, power, fan from a GPU's hwmon directory.
fn read_hwmon_gpu(h: &Path, g: &mut GpuSnap) {
    // Prefer "edge"/first temperature; amdgpu also has junction/mem.
    if g.temp.is_none() {
        let mut best = None;
        for f in sys::list(h) {
            let n = f.file_name().unwrap_or_default().to_string_lossy().to_string();
            if let Some(idx) = n.strip_prefix("temp").and_then(|r| r.strip_suffix("_input")) {
                let label = sys::read(h.join(format!("temp{idx}_label"))).unwrap_or_default();
                if let Some(v) = sys::num(&f).map(|v| v as f32 / 1000.0).filter(|v| *v > 0.0 && *v < 150.0) {
                    if best.is_none() || label == "edge" || label == "pkg" {
                        best = Some(v);
                    }
                }
            }
        }
        g.temp = best;
    }
    if g.power_w.is_none() {
        g.power_w = first_num(&[h.join("power1_average"), h.join("power1_input")]).map(|uw| uw as f32 / 1e6);
    }
    if g.power_limit_w.is_none() {
        g.power_limit_w = first_num(&[h.join("power1_cap"), h.join("power1_max")]).map(|uw| uw as f32 / 1e6).filter(|w| *w > 0.0);
    }
    g.fan_rpm = sys::num(h.join("fan1_input")).map(|v| v as u32).filter(|v| *v > 0).or(g.fan_rpm);
    if g.fan_pct.is_none() {
        if let (Some(pwm), max) = (sys::num(h.join("pwm1")), sys::num(h.join("pwm1_max")).unwrap_or(255)) {
            if max > 0 {
                g.fan_pct = Some((pwm * 100 / max) as u32);
            }
        }
    }
}

fn nvml_procs(dev: &nvml_wrapper::Device<'_>) -> Vec<(String, u64)> {
    let mut gp: HashMap<u32, u64> = HashMap::new();
    for p in dev
        .running_graphics_processes()
        .unwrap_or_default()
        .into_iter()
        .chain(dev.running_compute_processes().unwrap_or_default())
    {
        let used = match p.used_gpu_memory {
            nvml_wrapper::enums::device::UsedGpuMemory::Used(b) => b,
            _ => 0,
        };
        let e = gp.entry(p.pid).or_insert(0);
        *e = (*e).max(used);
    }
    let mut by_name: HashMap<String, u64> = HashMap::new();
    for (pid, used) in gp {
        let name = sys::read(format!("/proc/{pid}/comm")).unwrap_or_else(|| format!("pid {pid}"));
        *by_name.entry(name).or_insert(0) += used;
    }
    let mut v: Vec<(String, u64)> = by_name.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpm_parsing() {
        let d = std::env::temp_dir().join("bettermon-dpm-test");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("pp_dpm_sclk"), "0: 500Mhz\n1: 1800Mhz *\n2: 2500Mhz\n").unwrap();
        assert_eq!(dpm_clock(&d.join("pp_dpm_sclk")), (Some(1800), Some(2500)));
    }
}
