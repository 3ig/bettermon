//! Persistent settings, stored as JSON at ~/.config/bettermon/config.json.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Cpu,
    Gpu,
    Memory,
    Network,
    Disk,
    Sensors,
    Battery,
}

impl Kind {
    pub const ALL: [Kind; 7] = [Kind::Cpu, Kind::Gpu, Kind::Memory, Kind::Network, Kind::Disk, Kind::Sensors, Kind::Battery];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Cpu => "CPU",
            Kind::Gpu => "GPU",
            Kind::Memory => "Memory",
            Kind::Network => "Network",
            Kind::Disk => "Disk",
            Kind::Sensors => "Sensors",
            Kind::Battery => "Battery",
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            Kind::Cpu => "CPU",
            Kind::Gpu => "GPU",
            Kind::Memory => "MEM",
            Kind::Network => "NET",
            Kind::Disk => "DISK",
            Kind::Sensors => "TEMP",
            Kind::Battery => "BAT",
        }
    }

    pub fn modes(self) -> &'static [Mode] {
        match self {
            Kind::Cpu => &[Mode::Graph, Mode::Cores, Mode::Ring, Mode::Text, Mode::GraphOnly],
            Kind::Gpu => &[Mode::Graph, Mode::Ring, Mode::Text, Mode::GraphOnly],
            Kind::Memory => &[Mode::Bar, Mode::Ring, Mode::Graph, Mode::Text],
            Kind::Network => &[Mode::Graph, Mode::Text, Mode::GraphOnly],
            Kind::Disk => &[Mode::Graph, Mode::Text, Mode::Space],
            Kind::Sensors => &[Mode::Text],
            Kind::Battery => &[Mode::Bar, Mode::Ring, Mode::Text],
        }
    }
}

/// How an item is drawn in the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    /// History graph + value.
    Graph,
    /// History graph only.
    GraphOnly,
    /// Per-core meters + value (CPU).
    Cores,
    /// Mini ring gauge + value.
    Ring,
    /// Level bar + value (memory).
    Bar,
    /// Value only.
    Text,
    /// Disk space used (ring) instead of activity.
    Space,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Mode::Graph => "Graph",
            Mode::GraphOnly => "Graph only",
            Mode::Cores => "Cores",
            Mode::Ring => "Ring",
            Mode::Bar => "Bar",
            Mode::Text => "Text",
            Mode::Space => "Space",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Item {
    pub kind: Kind,
    pub enabled: bool,
    pub mode: Mode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Palette {
    Vivid,
    Pastel,
    Neon,
    Accent,
}

impl Palette {
    pub const ALL: [Palette; 4] = [Palette::Vivid, Palette::Pastel, Palette::Neon, Palette::Accent];
    pub fn name(self) -> &'static str {
        match self {
            Palette::Vivid => "Vivid",
            Palette::Pastel => "Pastel",
            Palette::Neon => "Neon",
            Palette::Accent => "Accent",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextSize {
    Small,
    Medium,
    Large,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TempUnit {
    Celsius,
    Fahrenheit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NetUnit {
    Bytes,
    Bits,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Range {
    M1,
    M5,
    M15,
    H1,
}

impl Range {
    pub const ALL: [Range; 4] = [Range::M1, Range::M5, Range::M15, Range::H1];
    pub fn secs(self) -> u64 {
        match self {
            Range::M1 => 60,
            Range::M5 => 300,
            Range::M15 => 900,
            Range::H1 => 3600,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Range::M1 => "1m",
            Range::M5 => "5m",
            Range::M15 => "15m",
            Range::H1 => "1h",
        }
    }
}

/// Color roles that can be overridden individually.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Role {
    CpuUser,
    CpuSystem,
    Gpu,
    GpuMemory,
    MemApp,
    MemCache,
    NetDown,
    NetUp,
    DiskRead,
    DiskWrite,
}

impl Role {
    pub const ALL: [Role; 10] = [
        Role::CpuUser,
        Role::CpuSystem,
        Role::Gpu,
        Role::GpuMemory,
        Role::MemApp,
        Role::MemCache,
        Role::NetDown,
        Role::NetUp,
        Role::DiskRead,
        Role::DiskWrite,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Role::CpuUser => "CPU user",
            Role::CpuSystem => "CPU system",
            Role::Gpu => "GPU",
            Role::GpuMemory => "GPU memory",
            Role::MemApp => "App memory",
            Role::MemCache => "Cached memory",
            Role::NetDown => "Download",
            Role::NetUp => "Upload",
            Role::DiskRead => "Disk read",
            Role::DiskWrite => "Disk write",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Metric {
    CpuUsage,
    GpuUsage,
    MemPressure,
    SwapUsage,
    CpuTemp,
    GpuTemp,
    DiskFree,
    NetDown,
    NetUp,
    Battery,
}

impl Metric {
    pub const ALL: [Metric; 10] = [
        Metric::CpuUsage,
        Metric::GpuUsage,
        Metric::MemPressure,
        Metric::SwapUsage,
        Metric::CpuTemp,
        Metric::GpuTemp,
        Metric::DiskFree,
        Metric::NetDown,
        Metric::NetUp,
        Metric::Battery,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Metric::CpuUsage => "CPU usage",
            Metric::GpuUsage => "GPU usage",
            Metric::MemPressure => "Memory pressure",
            Metric::SwapUsage => "Swap usage",
            Metric::CpuTemp => "CPU temperature",
            Metric::GpuTemp => "GPU temperature",
            Metric::DiskFree => "System disk free",
            Metric::NetDown => "Download speed",
            Metric::NetUp => "Upload speed",
            Metric::Battery => "Battery level",
        }
    }
    /// Unit shown next to the threshold; values are stored in these units.
    pub fn unit(self) -> &'static str {
        match self {
            Metric::CpuTemp | Metric::GpuTemp => "°C",
            Metric::NetDown | Metric::NetUp => "MB/s",
            _ => "%",
        }
    }
    pub fn step(self) -> f32 {
        match self {
            Metric::NetDown | Metric::NetUp => 1.0,
            _ => 5.0,
        }
    }
    pub fn max(self) -> f32 {
        match self {
            Metric::NetDown | Metric::NetUp => 1000.0,
            Metric::CpuTemp | Metric::GpuTemp => 110.0,
            _ => 100.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rule {
    pub metric: Metric,
    pub above: bool,
    pub threshold: f32,
    pub duration_s: u32,
    pub enabled: bool,
}

impl Default for Rule {
    fn default() -> Self {
        Self { metric: Metric::CpuUsage, above: true, threshold: 90.0, duration_s: 10, enabled: true }
    }
}

impl Rule {
    pub fn describe(&self) -> String {
        let dur = if self.duration_s == 0 { String::new() } else { format!(" for {} s", self.duration_s) };
        format!(
            "{} {} {}{}{}",
            self.metric.name(),
            if self.above { "above" } else { "below" },
            self.threshold,
            self.metric.unit(),
            dur
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub items: Vec<Item>,
    /// Show everything as a single panel button that opens the overview.
    pub combined: bool,
    pub show_labels: bool,
    pub text_size: TextSize,
    pub palette: Palette,
    pub colors: Vec<(Role, usize)>,
    pub temp_unit: TempUnit,
    pub net_unit: NetUnit,
    /// `None` = all physical interfaces.
    pub net_iface: Option<String>,
    pub interval_ms: u64,
    pub range: Range,
    /// Sensor labels shown in the panel's Sensors item (empty = CPU + GPU).
    pub panel_sensors: Vec<String>,
    pub show_processes: bool,
    pub process_count: usize,
    pub rules: Vec<Rule>,
    /// Smooth scrolling graphs and eased gauges in the popup.
    pub animations: bool,
    /// Also scroll the panel sparklines smoothly.
    pub animate_panel: bool,
    /// Draw every panel item in the panel's text color (white on a dark
    /// panel) instead of the color theme.
    pub panel_mono: bool,
    /// Desktop id of the app the "System Monitor" button opens
    /// (`None` = automatic: COSMIC System Monitor if installed).
    pub monitor_app: Option<String>,
    /// Custom command line; when set it takes precedence over `monitor_app`.
    pub monitor_command: Option<String>,
    /// Which GPU (PCI id) the panel and GPU tab follow; `None` = first.
    pub gpu: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            items: vec![
                Item { kind: Kind::Cpu, enabled: true, mode: Mode::Graph },
                Item { kind: Kind::Gpu, enabled: true, mode: Mode::Graph },
                Item { kind: Kind::Memory, enabled: true, mode: Mode::Bar },
                Item { kind: Kind::Network, enabled: true, mode: Mode::Graph },
                Item { kind: Kind::Disk, enabled: false, mode: Mode::Graph },
                Item { kind: Kind::Sensors, enabled: true, mode: Mode::Text },
                // Hidden automatically on machines without a battery.
                Item { kind: Kind::Battery, enabled: true, mode: Mode::Bar },
            ],
            combined: false,
            show_labels: true,
            text_size: TextSize::Medium,
            palette: Palette::Vivid,
            colors: Vec::new(),
            temp_unit: TempUnit::Celsius,
            net_unit: NetUnit::Bytes,
            net_iface: None,
            interval_ms: 1000,
            range: Range::M1,
            panel_sensors: Vec::new(),
            show_processes: true,
            process_count: 5,
            rules: Vec::new(),
            animations: true,
            animate_panel: false,
            panel_mono: false,
            monitor_app: None,
            monitor_command: None,
            gpu: None,
        }
    }
}

fn dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("bettermon"))
}

impl Config {
    pub fn load() -> Self {
        let mut c: Config = dir()
            .and_then(|d| fs::read_to_string(d.join("config.json")).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        // Make sure every kind is present exactly once (new kinds get appended).
        let mut seen = Vec::new();
        c.items.retain(|i| {
            let fresh = !seen.contains(&i.kind);
            seen.push(i.kind);
            fresh
        });
        for k in Kind::ALL {
            if !c.items.iter().any(|i| i.kind == k) {
                // New kinds that hide themselves when unsupported start enabled.
                let enabled = k == Kind::Battery;
                c.items.push(Item { kind: k, enabled, mode: k.modes()[0] });
            }
        }
        for i in &mut c.items {
            if !i.kind.modes().contains(&i.mode) {
                i.mode = i.kind.modes()[0];
            }
        }
        c.interval_ms = c.interval_ms.clamp(250, 10_000);
        c.process_count = c.process_count.clamp(3, 10);
        c
    }

    pub fn save(&self) {
        let Some(d) = dir() else { return };
        let _ = fs::create_dir_all(&d);
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let tmp = d.join("config.json.tmp");
            if fs::write(&tmp, s).is_ok() {
                let _ = fs::rename(tmp, d.join("config.json"));
            }
        }
    }

    pub fn item_mut(&mut self, k: Kind) -> &mut Item {
        self.items.iter_mut().find(|i| i.kind == k).expect("all kinds present")
    }

    pub fn color_override(&self, r: Role) -> Option<usize> {
        self.colors.iter().find(|(role, _)| *role == r).map(|(_, i)| *i)
    }

    pub fn set_color(&mut self, r: Role, idx: Option<usize>) {
        self.colors.retain(|(role, _)| *role != r);
        if let Some(i) = idx {
            self.colors.push((r, i));
        }
    }
}
