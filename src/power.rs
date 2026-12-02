//! Laptop/system batteries and AC state from /sys/class/power_supply.
//!
//! Peripheral batteries (mice, keyboards, headsets) carry `scope=Device` and
//! are reported separately as [`crate::sensors::Battery`].

use std::path::Path;

use crate::sys;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Charging,
    Discharging,
    Full,
    NotCharging,
    Unknown,
}

#[derive(Debug, Clone)]
pub struct SystemBattery {
    pub name: String,
    /// 0..=1
    pub level: f32,
    pub status: Status,
    /// Positive while discharging or charging (magnitude).
    pub power_w: Option<f32>,
    pub time_left_s: Option<u64>,
    pub energy_now_wh: Option<f32>,
    pub energy_full_wh: Option<f32>,
    pub energy_design_wh: Option<f32>,
    pub cycles: Option<u32>,
    pub technology: Option<String>,
}

impl SystemBattery {
    pub fn health(&self) -> Option<f32> {
        match (self.energy_full_wh, self.energy_design_wh) {
            (Some(f), Some(d)) if d > 0.0 => Some((f / d).min(1.2)),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct PowerSnap {
    pub batteries: Vec<SystemBattery>,
    pub ac_online: Option<bool>,
}

impl PowerSnap {
    /// Combined view of all system batteries (some laptops have two).
    pub fn main(&self) -> Option<SystemBattery> {
        match self.batteries.len() {
            0 => None,
            1 => self.batteries.first().cloned(),
            _ => {
                let sum = |f: fn(&SystemBattery) -> Option<f32>| -> Option<f32> {
                    self.batteries.iter().map(f).sum::<Option<f32>>()
                };
                let now = sum(|b| b.energy_now_wh);
                let full = sum(|b| b.energy_full_wh);
                let mut b = self.batteries[0].clone();
                b.name = "Batteries".into();
                if let (Some(n), Some(f)) = (now, full) {
                    if f > 0.0 {
                        b.level = n / f;
                    }
                }
                b.energy_now_wh = now;
                b.energy_full_wh = full;
                b.energy_design_wh = sum(|b| b.energy_design_wh);
                b.power_w = sum(|b| b.power_w);
                b.status = if self.batteries.iter().any(|x| x.status == Status::Charging) {
                    Status::Charging
                } else if self.batteries.iter().any(|x| x.status == Status::Discharging) {
                    Status::Discharging
                } else {
                    b.status
                };
                b.time_left_s = estimate(b.status, now, full, b.power_w);
                Some(b)
            }
        }
    }
}

fn estimate(status: Status, now: Option<f32>, full: Option<f32>, power: Option<f32>) -> Option<u64> {
    let p = power.filter(|p| *p > 0.1)?;
    let hours = match status {
        Status::Discharging => now? / p,
        Status::Charging => (full? - now?).max(0.0) / p,
        _ => return None,
    };
    Some((hours * 3600.0) as u64)
}

fn read_battery(dir: &Path) -> Option<SystemBattery> {
    let r = |f: &str| sys::read(dir.join(f));
    let n = |f: &str| sys::num(dir.join(f));
    if r("type").as_deref() != Some("Battery") || r("scope").as_deref() == Some("Device") {
        return None;
    }
    if r("present").as_deref() == Some("0") {
        return None;
    }
    let status = match r("status").as_deref() {
        Some("Charging") => Status::Charging,
        Some("Discharging") => Status::Discharging,
        Some("Full") => Status::Full,
        Some("Not charging") => Status::NotCharging,
        _ => Status::Unknown,
    };
    // µV for voltage; energy in µWh, or charge in µAh (convert with voltage).
    let volts = n("voltage_now").or(n("voltage_min_design")).map(|v| v as f32 / 1e6);
    let wh = |e: &str, c: &str| -> Option<f32> {
        n(e).map(|v| v as f32 / 1e6).or_else(|| Some(n(c)? as f32 / 1e6 * volts?))
    };
    let energy_now = wh("energy_now", "charge_now");
    let energy_full = wh("energy_full", "charge_full");
    let energy_design = wh("energy_full_design", "charge_full_design");
    let power = n("power_now")
        .map(|v| v.unsigned_abs() as f32 / 1e6)
        .or_else(|| Some(n("current_now")?.unsigned_abs() as f32 / 1e6 * volts?))
        .filter(|p| *p > 0.0);
    let level = n("capacity")
        .map(|c| c as f32 / 100.0)
        .or_else(|| match (energy_now, energy_full) {
            (Some(a), Some(b)) if b > 0.0 => Some(a / b),
            _ => None,
        })?
        .clamp(0.0, 1.0);
    let name = match (r("manufacturer"), r("model_name")) {
        (Some(m), Some(md)) if !m.is_empty() && !md.is_empty() => format!("{m} {md}"),
        (_, Some(md)) if !md.is_empty() => md,
        _ => dir.file_name()?.to_string_lossy().to_string(),
    };
    Some(SystemBattery {
        name,
        level,
        status,
        power_w: power,
        time_left_s: estimate(status, energy_now, energy_full, power),
        energy_now_wh: energy_now,
        energy_full_wh: energy_full,
        energy_design_wh: energy_design,
        cycles: n("cycle_count").filter(|c| *c > 0).map(|c| c as u32),
        technology: r("technology").filter(|t| !t.is_empty() && t != "Unknown"),
    })
}

pub fn read() -> PowerSnap {
    let mut snap = PowerSnap::default();
    for dir in sys::list(sys::path("/sys/class/power_supply")) {
        let t = sys::read(dir.join("type"));
        match t.as_deref() {
            Some("Mains") | Some("USB") if snap.ac_online != Some(true) => {
                if let Some(o) = sys::read(dir.join("online")) {
                    snap.ac_online = Some(o == "1");
                }
            }
            Some("Battery") => {
                if let Some(b) = read_battery(&dir) {
                    snap.batteries.push(b);
                }
            }
            _ => {}
        }
    }
    snap
}

pub fn fmt_duration(s: u64) -> String {
    let h = s / 3600;
    let m = (s % 3600) / 60;
    if h > 0 { format!("{h}h {m:02}m") } else { format!("{m}m") }
}
