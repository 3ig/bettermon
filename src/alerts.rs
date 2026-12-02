//! Rule evaluation and desktop notifications.

use std::time::{Duration, Instant};

use crate::config::{Metric, Rule};
use crate::sensors::Snapshot;

pub fn metric_value(m: Metric, s: &Snapshot, gpu: Option<&str>) -> Option<f32> {
    Some(match m {
        Metric::CpuUsage => s.cpu.total * 100.0,
        Metric::GpuUsage => s.gpu(gpu)?.util? * 100.0,
        Metric::MemPressure => s.mem.pressure() * 100.0,
        Metric::SwapUsage => {
            if s.mem.swap_total == 0 {
                return None;
            }
            s.mem.swap_used as f32 / s.mem.swap_total as f32 * 100.0
        }
        Metric::CpuTemp => s.cpu.temp?,
        Metric::GpuTemp => s.gpu(gpu)?.temp?,
        Metric::DiskFree => {
            let v = s.disk.volumes.iter().find(|v| v.mount == "/")?;
            v.available as f32 / v.total.max(1) as f32 * 100.0
        }
        Metric::NetDown => (s.net.rx_bps / 1_048_576.0) as f32,
        Metric::NetUp => (s.net.tx_bps / 1_048_576.0) as f32,
        Metric::Battery => s.power.main()?.level * 100.0,
    })
}

#[derive(Default, Clone)]
struct RuleState {
    since: Option<Instant>,
    fired: bool,
}

#[derive(Default)]
pub struct Alerts {
    state: Vec<RuleState>,
}

impl Alerts {
    /// Evaluate every rule against the snapshot, notifying once per episode
    /// (a rule re-arms after its condition stops being true).
    pub fn check(&mut self, rules: &[Rule], s: &Snapshot, gpu: Option<&str>) {
        self.state.resize(rules.len(), RuleState::default());
        let now = Instant::now();
        for (rule, st) in rules.iter().zip(self.state.iter_mut()) {
            if !rule.enabled {
                *st = RuleState::default();
                continue;
            }
            let Some(v) = metric_value(rule.metric, s, gpu) else { continue };
            let hit = if rule.above { v > rule.threshold } else { v < rule.threshold };
            if !hit {
                *st = RuleState::default();
                continue;
            }
            let since = *st.since.get_or_insert(now);
            if !st.fired && now.duration_since(since) >= Duration::from_secs(rule.duration_s as u64) {
                st.fired = true;
                let value = match rule.metric.unit() {
                    "MB/s" => format!("{v:.1} MB/s"),
                    u => format!("{v:.0}{u}"),
                };
                notify(&format!("{} is {}", rule.metric.name(), value), &rule.describe());
            }
        }
    }

    /// Call when rules are edited so states line up with indices again.
    pub fn reset(&mut self) {
        self.state.clear();
    }
}

pub fn notify(summary: &str, body: &str) {
    let _ = std::process::Command::new("notify-send")
        .args([
            "--app-name=Bettermon",
            "--icon=io.github._3ig.Bettermon",
            summary,
            body,
        ])
        .spawn()
        .map(|mut c| std::thread::spawn(move || c.wait()));
}
