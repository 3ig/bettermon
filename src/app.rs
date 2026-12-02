use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cosmic::app::{Core, Task};
use cosmic::iced::window::Id;
use cosmic::iced::{Color, Limits, Rectangle, Subscription};
use cosmic::surface::action::{app_popup, destroy_popup};
use cosmic::{Element, widget};

use crate::alerts::{self, Alerts};
use crate::config::{Config, Kind, Metric, Mode, NetUnit, Palette, Range, Role, TempUnit, TextSize};
use crate::history::History;
use crate::palette::Colors;
use crate::sensors::{Sampler, Snapshot, fmt_rate_short, fmt_rate_u};

pub const APP_ID: &str = "io.github._3ig.Bettermon";
pub const POPUP_WIDTH: f32 = 460.0;
/// Samples kept per series (2 h at 1 s, 1 h at 0.5 s).
const HISTORY: usize = 7200;
/// Max points drawn per graph; longer ranges are bucketed down to this.
pub const GRAPH_POINTS: usize = 180;
/// Easing time constant for animated values.
const EASE_TAU: f32 = 0.16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Overview,
    Cpu,
    Gpu,
    Memory,
    Network,
    Disks,
    Sensors,
    Battery,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Panel,
    Appearance,
    Alerts,
    General,
}

#[derive(Debug, Clone)]
pub enum Message {
    Tick,
    /// A sample finished on the background thread. `full` = also record it
    /// in the histories (false for an out-of-band process-list refresh).
    Sampled(Box<Snapshot>, bool),
    Frame,
    Open(Tab, Rectangle<i32>),
    PopupClosed(Id),
    SelectTab(Tab),
    OpenMonitor,
    // settings
    Page(Page),
    Expand(Option<Kind>),
    ItemEnabled(Kind, bool),
    ItemMode(Kind, Mode),
    MoveItem(Kind, i32),
    Combined(bool),
    ShowLabels(bool),
    TextSize(TextSize),
    Palette(Palette),
    SetColor(Role, Option<usize>),
    ResetColors,
    TempUnit(TempUnit),
    NetUnit(NetUnit),
    NetIface(Option<String>),
    Interval(u64),
    Range(Range),
    Animations(bool),
    AnimatePanel(bool),
    PanelMono(bool),
    ExpandRole(Option<Role>),
    MonitorApp(Option<String>),
    MonitorCustom,
    MonitorCommand(String),
    SelectGpu(String),
    Shot(cosmic::iced::window::Screenshot),
    ShowProcesses(bool),
    ProcessCount(usize),
    PanelSensor(String, bool),
    // alerts
    AddRule,
    EditRule(Option<usize>),
    RuleMetric(usize, Metric),
    RuleAbove(usize, bool),
    RuleThreshold(usize, f32),
    RuleDuration(usize, u32),
    RuleEnabled(usize, bool),
    DeleteRule(usize),
    TestNotification,
}

pub struct Histories {
    pub cpu_user: History,
    pub cpu_sys: History,
    pub cpu_total: History,
    pub gpu: History,
    pub gpu_vram: History,
    pub mem: History,
    pub rx: History,
    pub tx: History,
    pub rd: History,
    pub wr: History,
    pub bat_level: History,
    pub bat_power: History,
}

impl Histories {
    fn new() -> Self {
        let h = || History::new(HISTORY);
        Self { cpu_user: h(), cpu_sys: h(), cpu_total: h(), gpu: h(), gpu_vram: h(), mem: h(), rx: h(), tx: h(), rd: h(), wr: h(), bat_level: h(), bat_power: h() }
    }
}

/// Values eased toward their targets every animation frame.
pub struct Anim {
    pub last_sample: Instant,
    last_frame: Instant,
    vals: HashMap<&'static str, f32>,
    pub cores: Vec<f32>,
}

/// Graph data prepared for drawing.
pub struct Window {
    pub values: Vec<f32>,
    pub slots: usize,
    pub phase: f32,
    pub span: f32,
}

pub struct App {
    pub core: Core,
    pub popup: Option<Id>,
    pub tab: Tab,
    pub page: Page,
    pub expanded: Option<Kind>,
    pub expanded_role: Option<Role>,
    /// Installed system-monitor apps, found once at startup.
    pub monitor_apps: Vec<crate::apps::MonitorApp>,
    pub editing_rule: Option<usize>,
    pub config: Config,
    /// Sampling runs on a worker thread so slow reads never stall the UI.
    sampler: Arc<Mutex<Sampler>>,
    sampling: bool,
    pub snap: Snapshot,
    pub hist: Histories,
    alerts: Alerts,
    pub anim: Anim,
    /// Debug mode: render everything in a normal window and cycle tabs.
    pub gallery: bool,
    gallery_ticks: u32,
    /// README screenshot mode: output directory and current step.
    pub shots: Option<(std::path::PathBuf, usize)>,
}

/// What each README screenshot shows: (file name, tab, settings page, panel variant).
/// Panel variant 0 = popup, 1 = default panel, 2 = alternative panel styles.
pub const SHOTS: [(&str, Tab, Page, u8); 10] = [
    ("panel", Tab::Overview, Page::Panel, 1),
    ("panel-styles", Tab::Overview, Page::Panel, 2),
    ("overview", Tab::Overview, Page::Panel, 0),
    ("cpu", Tab::Cpu, Page::Panel, 0),
    ("gpu", Tab::Gpu, Page::Panel, 0),
    ("memory", Tab::Memory, Page::Panel, 0),
    ("network", Tab::Network, Page::Panel, 0),
    ("sensors", Tab::Sensors, Page::Panel, 0),
    ("settings-panel", Tab::Settings, Page::Panel, 0),
    ("settings-appearance", Tab::Settings, Page::Appearance, 0),
];
fn shot_warmup() -> u32 {
    std::env::var("BETTERMON_SHOTS_WARMUP").ok().and_then(|v| v.parse().ok()).unwrap_or(62)
}

/// Optional: capture only the shot with this name.
fn shot_only() -> Option<usize> {
    let name = std::env::var("BETTERMON_SHOTS_ONLY").ok()?;
    SHOTS.iter().position(|s| s.0 == name)
}

impl cosmic::Application for App {
    type Executor = cosmic::SingleThreadExecutor;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = APP_ID;

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, _flags: ()) -> (Self, Task<Message>) {
        let config = Config::load();
        let mut sampler = Sampler::new();
        let snap = sampler.sample(false, config.net_iface.as_deref());
        let now = Instant::now();
        let mut app = App {
            core,
            popup: None,
            tab: if std::env::var("BETTERMON_GALLERY").as_deref() == Ok("settings") { Tab::Settings } else { Tab::Overview },
            page: Page::Panel,
            expanded: None,
            expanded_role: None,
            monitor_apps: crate::apps::discover(),
            editing_rule: None,
            config,
            sampler: Arc::new(Mutex::new(sampler)),
            sampling: false,
            snap: Snapshot::default(),
            hist: Histories::new(),
            alerts: Alerts::default(),
            anim: Anim { last_sample: now, last_frame: now, vals: HashMap::new(), cores: Vec::new() },
            gallery: std::env::var_os("BETTERMON_GALLERY").is_some() || std::env::var_os("BETTERMON_SHOTS").is_some(),
            gallery_ticks: 0,
            shots: std::env::var_os("BETTERMON_SHOTS").map(|d| (std::path::PathBuf::from(d), shot_only().unwrap_or(0))),
        };
        if app.shots.is_some() {
            // Screenshots always show the defaults, never the user's setup.
            app.config = Config::default();
            app.core.window.show_headerbar = false;
            app.apply_shot_step(app.shots.as_ref().map(|s| s.1).unwrap_or(0));
        }
        app.ingest(snap);
        (app, Task::none())
    }

    fn on_close_requested(&self, id: Id) -> Option<Message> {
        Some(Message::PopupClosed(id))
    }

    fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![cosmic::iced::time::every(Duration::from_millis(self.config.interval_ms)).map(|_| Message::Tick)];
        if self.animating() {
            // ~30 fps while something on screen is animating: graphs move only a few
            // pixels per second, so this is visually smooth at half the cost.
            subs.push(cosmic::iced::time::every(Duration::from_millis(33)).map(|_| Message::Frame));
        }
        Subscription::batch(subs)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        let mut save = true;
        match message {
            Message::Tick => {
                if let Some((_, step)) = &self.shots {
                    self.gallery_ticks += 1;
                    let t = self.gallery_ticks;
                    let step = *step;
                    let mut tasks = Vec::new();
                    let w = shot_warmup();
                    if t >= w && (t - w) % 3 == 2 && step < SHOTS.len() {
                        if let Some(id) = self.core.main_window_id() {
                            tasks.push(cosmic::iced::window::screenshot(id).map(|s| cosmic::Action::App(Message::Shot(s))));
                        }
                    }
                    if !self.sampling {
                        self.sampling = true;
                        tasks.push(self.sample_task(wants_procs(self.tab), true));
                    }
                    return Task::batch(tasks);
                }
                if self.gallery {
                    self.gallery_ticks += 1;
                    if self.gallery_ticks % 4 == 0 && self.tab == Tab::Settings && self.page != Page::General {
                        self.page = match self.page {
                            Page::Panel => Page::Appearance,
                            Page::Appearance => Page::Alerts,
                            _ => Page::General,
                        };
                    } else if self.gallery_ticks % 4 == 0 {
                        const ORDER: [Tab; 9] = [
                            Tab::Overview,
                            Tab::Cpu,
                            Tab::Gpu,
                            Tab::Memory,
                            Tab::Network,
                            Tab::Disks,
                            Tab::Sensors,
                            Tab::Battery,
                            Tab::Settings,
                        ];
                        let i = ORDER.iter().position(|t| *t == self.tab).unwrap_or(0);
                        self.tab = ORDER[(i + 1) % ORDER.len()];
                    }
                }
                if self.sampling {
                    // Previous sample still running; skip rather than queue up.
                    return Task::none();
                }
                self.sampling = true;
                let want = (self.popup.is_some() || self.gallery) && wants_procs(self.tab);
                return self.sample_task(want, true);
            }
            Message::Sampled(mut snap, full) => {
                save = false;
                if self.shots.is_some() {
                    sanitize(&mut snap);
                }
                if full {
                    self.sampling = false;
                    self.ingest(*snap);
                    self.alerts.check(&self.config.rules, &self.snap, self.config.gpu.as_deref());
                } else {
                    self.snap.procs = snap.procs;
                    self.snap.gpu_procs = snap.gpu_procs;
                }
            }
            Message::Frame => {
                save = false;
                self.step_anim();
            }
            Message::Open(tab, anchor) => {
                if let Some(id) = self.popup.take() {
                    let same = self.tab == tab;
                    self.tab = tab;
                    let close = cosmic::task::message(cosmic::Action::Surface(destroy_popup(id)));
                    if same {
                        return close;
                    }
                    return close.chain(self.open_popup(anchor)).chain(self.refresh_procs());
                }
                self.tab = tab;
                self.snap_anim();
                return self.open_popup(anchor).chain(self.refresh_procs());
            }
            Message::PopupClosed(id) => {
                save = false;
                if self.popup == Some(id) {
                    self.popup = None;
                }
            }
            Message::SelectTab(tab) => {
                self.tab = tab;
                return self.refresh_procs();
            }
            Message::OpenMonitor => {
                save = false;
                self.launch_monitor();
                if let Some(id) = self.popup.take() {
                    return cosmic::task::message(cosmic::Action::Surface(destroy_popup(id)));
                }
            }
            Message::Page(p) => {
                save = false;
                self.page = p;
                self.editing_rule = None;
            }
            Message::Expand(k) => {
                save = false;
                self.expanded = k;
            }
            Message::ItemEnabled(k, v) => self.config.item_mut(k).enabled = v,
            Message::ItemMode(k, m) => self.config.item_mut(k).mode = m,
            Message::MoveItem(k, dir) => {
                let items = &mut self.config.items;
                if let Some(i) = items.iter().position(|it| it.kind == k) {
                    let j = i as i32 + dir;
                    if j >= 0 && (j as usize) < items.len() {
                        items.swap(i, j as usize);
                    }
                }
            }
            Message::Combined(v) => self.config.combined = v,
            Message::ShowLabels(v) => self.config.show_labels = v,
            Message::TextSize(v) => self.config.text_size = v,
            Message::Palette(p) => {
                self.config.palette = p;
                self.config.colors.clear();
            }
            Message::SetColor(r, i) => self.config.set_color(r, i),
            Message::ResetColors => self.config.colors.clear(),
            Message::TempUnit(u) => self.config.temp_unit = u,
            Message::NetUnit(u) => self.config.net_unit = u,
            Message::NetIface(i) => {
                self.config.net_iface = i;
                self.sampler.lock().unwrap().reset_net();
                self.hist.rx = History::new(HISTORY);
                self.hist.tx = History::new(HISTORY);
            }
            Message::Interval(ms) => self.config.interval_ms = ms,
            Message::Range(r) => self.config.range = r,
            Message::Animations(v) => self.config.animations = v,
            Message::AnimatePanel(v) => self.config.animate_panel = v,
            Message::PanelMono(v) => self.config.panel_mono = v,
            Message::ExpandRole(r) => {
                save = false;
                self.expanded_role = r;
            }
            Message::MonitorApp(id) => {
                self.config.monitor_app = id;
                self.config.monitor_command = None;
            }
            Message::MonitorCustom => {
                if self.config.monitor_command.is_none() {
                    self.config.monitor_command = Some(String::new());
                }
            }
            Message::MonitorCommand(s) => self.config.monitor_command = Some(s),
            Message::Shot(shot) => {
                if let Some((dir, step)) = &mut self.shots {
                    let name = SHOTS[*step].0;
                    let _ = std::fs::create_dir_all(&*dir);
                    let raw = dir.join(format!("{name}.{}x{}.rgba", shot.size.width, shot.size.height));
                    let _ = std::fs::write(raw, &shot.rgba[..]);
                    *step += 1;
                    let next = *step;
                    if next >= SHOTS.len() || shot_only().is_some() {
                        std::process::exit(0);
                    }
                    self.apply_shot_step(next);
                    return self.refresh_procs();
                }
            }
            Message::SelectGpu(id) => {
                self.config.gpu = Some(id);
                self.hist.gpu = History::new(HISTORY);
                self.hist.gpu_vram = History::new(HISTORY);
            }
            Message::ShowProcesses(v) => self.config.show_processes = v,
            Message::ProcessCount(n) => self.config.process_count = n.clamp(3, 10),
            Message::PanelSensor(label, on) => {
                let mut list = self.panel_sensor_labels();
                list.retain(|l| *l != label && !l.starts_with('\u{0}'));
                if on {
                    list.push(label);
                }
                if list.is_empty() {
                    // Remember "none selected" so the default doesn't come back.
                    list.push(String::from("\u{0}none"));
                }
                self.config.panel_sensors = list;
            }
            Message::AddRule => {
                self.config.rules.push(Default::default());
                self.editing_rule = Some(self.config.rules.len() - 1);
                self.alerts.reset();
            }
            Message::EditRule(i) => {
                save = false;
                self.editing_rule = i;
            }
            Message::RuleMetric(i, m) => {
                if let Some(r) = self.config.rules.get_mut(i) {
                    if r.metric != m {
                        r.metric = m;
                        r.threshold = match m {
                            Metric::CpuTemp => 85.0,
                            Metric::GpuTemp => 80.0,
                            Metric::DiskFree => 10.0,
                            Metric::Battery => 20.0,
                            Metric::NetDown | Metric::NetUp => 50.0,
                            _ => 90.0,
                        };
                        r.above = !matches!(m, Metric::DiskFree | Metric::Battery);
                    }
                }
                self.alerts.reset();
            }
            Message::RuleAbove(i, v) => {
                if let Some(r) = self.config.rules.get_mut(i) {
                    r.above = v;
                }
            }
            Message::RuleThreshold(i, v) => {
                if let Some(r) = self.config.rules.get_mut(i) {
                    r.threshold = v.clamp(0.0, r.metric.max());
                }
            }
            Message::RuleDuration(i, v) => {
                if let Some(r) = self.config.rules.get_mut(i) {
                    r.duration_s = v.min(3600);
                }
            }
            Message::RuleEnabled(i, v) => {
                if let Some(r) = self.config.rules.get_mut(i) {
                    r.enabled = v;
                }
            }
            Message::DeleteRule(i) => {
                if i < self.config.rules.len() {
                    self.config.rules.remove(i);
                }
                self.editing_rule = None;
                self.alerts.reset();
            }
            Message::TestNotification => {
                save = false;
                alerts::notify("Bettermon notifications work", "This is how your alerts will look.");
            }
        }
        if save {
            self.config.save();
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        if let Some((_, step)) = &self.shots {
            return self.shot_view(SHOTS[*step].3);
        }
        if self.gallery {
            return cosmic::iced::widget::column![
                widget::container(self.panel_content()).padding(8).height(cosmic::iced::Length::Fixed(48.0)),
                self.popup_view(),
            ]
            .into();
        }
        self.panel_view()
    }

    fn view_window(&self, id: Id) -> Element<'_, Message> {
        if Some(id) != self.popup {
            return widget::text("").into();
        }
        self.core
            .applet
            .popup_container(self.popup_view())
            .limits(Limits::NONE.min_width(POPUP_WIDTH).max_width(POPUP_WIDTH).min_height(1.0).max_height(940.0))
            .into()
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(cosmic::applet::style())
    }
}

impl App {
    fn ingest(&mut self, s: Snapshot) {
        let h = &mut self.hist;
        h.cpu_user.push(s.cpu.user);
        h.cpu_sys.push(s.cpu.system);
        h.cpu_total.push(s.cpu.total);
        if let Some(g) = s.gpu(self.config.gpu.as_deref()) {
            h.gpu.push(g.util_or_zero());
            h.gpu_vram.push(g.vram_frac().unwrap_or(0.0));
        }
        h.mem.push(s.mem.pressure());
        h.rx.push(s.net.rx_bps as f32);
        h.tx.push(s.net.tx_bps as f32);
        h.rd.push(s.disk.read_bps as f32);
        h.wr.push(s.disk.write_bps as f32);
        if let Some(b) = s.power.main() {
            h.bat_level.push(b.level);
            h.bat_power.push(b.power_w.unwrap_or(0.0));
        }
        self.snap = s;
        self.anim.last_sample = Instant::now();
    }

    /// The app the footer button opens, if it is one of the discovered apps.
    pub fn gpu(&self) -> Option<&crate::gpu::GpuSnap> {
        self.snap.gpu(self.config.gpu.as_deref())
    }

    pub fn monitor_choice(&self) -> Option<&crate::apps::MonitorApp> {
        match &self.config.monitor_app {
            Some(id) => self.monitor_apps.iter().find(|a| &a.id == id),
            None => self.monitor_apps.first(),
        }
    }

    /// Label for the footer button.
    pub fn monitor_label(&self) -> String {
        if let Some(cmd) = self.config.monitor_command.as_deref().filter(|c| !c.trim().is_empty()) {
            let bin = cmd.split_whitespace().next().unwrap_or(cmd);
            return bin.rsplit('/').next().unwrap_or(bin).to_string();
        }
        match self.monitor_choice() {
            Some(a) if a.id == "com.system76.CosmicMonitor" => "System Monitor".into(),
            Some(a) => a.name.clone(),
            None => "System Monitor".into(),
        }
    }

    fn launch_monitor(&self) {
        if let Some(cmd) = self.config.monitor_command.as_deref().filter(|c| !c.trim().is_empty()) {
            crate::apps::launch_command(cmd);
        } else if let Some(app) = self.monitor_choice() {
            app.launch();
        } else {
            crate::apps::launch_command("cosmic-monitor");
        }
    }

    /// Fetch the process lists right away (off-thread) when a tab that shows
    /// them is opened, instead of waiting for the next tick.
    fn refresh_procs(&self) -> Task<Message> {
        if wants_procs(self.tab) { self.sample_task(true, false) } else { Task::none() }
    }

    fn sample_task(&self, want_procs: bool, full: bool) -> Task<Message> {
        let sampler = self.sampler.clone();
        let iface = self.config.net_iface.clone();
        cosmic::task::future(async move {
            let (tx, rx) = cosmic::iced::futures::channel::oneshot::channel();
            std::thread::spawn(move || {
                let snap = sampler.lock().unwrap_or_else(|e| e.into_inner()).sample(want_procs, iface.as_deref());
                let _ = tx.send(snap);
            });
            match rx.await {
                Ok(snap) => Message::Sampled(Box::new(snap), full),
                // Worker died; unblock the next tick.
                Err(_) => Message::Sampled(Box::default(), false),
            }
        })
    }

    fn open_popup(&mut self, anchor: Rectangle<i32>) -> Task<Message> {
        cosmic::task::message(cosmic::Action::Surface(app_popup::<App>(
            |_| Default::default(),
            move |state: &mut App| {
                let new_id = Id::unique();
                state.popup = Some(new_id);
                let mut s = state.core.applet.get_popup_settings(state.core.main_window_id().unwrap(), new_id, None, None, None);
                s.positioner.anchor_rect = anchor;
                s.positioner.size_limits =
                    Limits::NONE.min_width(POPUP_WIDTH).max_width(POPUP_WIDTH).min_height(1.0).max_height(940.0);
                s
            },
            None,
        )))
    }

    // ------------------------------------------------------------ colors --

    pub fn colors(&self) -> Colors {
        let theme = cosmic::theme::active();
        let cos = theme.cosmic();
        Colors::new(cos.accent_color().into(), cos.background(false).on.into())
    }

    pub fn color(&self, r: Role) -> Color {
        self.colors().get(&self.config, r)
    }

    // ------------------------------------------------------------- units --

    pub fn temp(&self, c: f32) -> String {
        match self.config.temp_unit {
            TempUnit::Celsius => format!("{c:.0}°"),
            TempUnit::Fahrenheit => format!("{:.0}°", c * 9.0 / 5.0 + 32.0),
        }
    }

    pub fn temp_full(&self, c: f32) -> String {
        match self.config.temp_unit {
            TempUnit::Celsius => format!("{c:.0} °C"),
            TempUnit::Fahrenheit => format!("{:.0} °F", c * 9.0 / 5.0 + 32.0),
        }
    }

    pub fn rate(&self, bps: f64) -> String {
        fmt_rate_u(bps, self.config.net_unit == NetUnit::Bits)
    }

    pub fn rate_short(&self, bps: f64) -> String {
        fmt_rate_short(bps, self.config.net_unit == NetUnit::Bits)
    }

    pub fn default_panel_sensors(&self) -> Vec<String> {
        let mut v = Vec::new();
        if let Some(t) = self.snap.temps.iter().find(|t| t.group == "CPU") {
            v.push(t.label.clone());
        }
        if let Some(t) = self.snap.temps.iter().find(|t| t.group == "GPU") {
            v.push(t.label.clone());
        }
        v
    }

    pub fn panel_sensor_labels(&self) -> Vec<String> {
        if self.config.panel_sensors.is_empty() {
            self.default_panel_sensors()
        } else {
            self.config.panel_sensors.clone()
        }
    }

    // --------------------------------------------------------- animation --

    fn animating(&self) -> bool {
        if !self.config.animations {
            return false;
        }
        let panel = self.config.animate_panel
            && self.config.items.iter().any(|i| {
                i.enabled && matches!(i.mode, Mode::Graph | Mode::GraphOnly | Mode::Cores | Mode::Ring | Mode::Bar)
            });
        self.popup.is_some() || self.gallery || panel
    }

    /// Progress (0..=1) from the last sample toward the next one.
    pub fn phase(&self) -> f32 {
        if !self.config.animations {
            return 1.0;
        }
        let dt = self.anim.last_sample.elapsed().as_secs_f32();
        (dt / (self.config.interval_ms as f32 / 1000.0)).clamp(0.0, 1.0)
    }

    /// Panel sparklines only scroll when panel animation is on.
    pub fn panel_phase(&self) -> f32 {
        if self.config.animate_panel { self.phase() } else { 1.0 }
    }

    /// Animated value for `key`, falling back to the target.
    pub fn a(&self, key: &'static str, target: f32) -> f32 {
        if !self.config.animations {
            return target;
        }
        self.anim.vals.get(key).copied().unwrap_or(target)
    }

    pub fn cores(&self) -> Vec<f32> {
        if self.config.animations && self.anim.cores.len() == self.snap.cpu.cores.len() {
            self.anim.cores.clone()
        } else {
            self.snap.cpu.cores.clone()
        }
    }

    fn targets(&self) -> Vec<(&'static str, f32)> {
        let s = &self.snap;
        let m = &s.mem;
        let t = m.total.max(1) as f32;
        let mut v = vec![
            ("cpu", s.cpu.total),
            ("mem", m.pressure()),
            ("mem_app", m.app as f32 / t),
            ("mem_cache", m.cache as f32 / t),
            ("swap", if m.swap_total > 0 { m.swap_used as f32 / m.swap_total as f32 } else { 0.0 }),
            ("cpu_temp", s.cpu.temp.unwrap_or(0.0)),
            ("battery", s.power.main().map(|b| b.level).unwrap_or(0.0)),
        ];
        if let Some(g) = s.gpu(self.config.gpu.as_deref()) {
            v.push(("gpu", g.util_or_zero()));
            v.push(("vram", g.vram_frac().unwrap_or(0.0)));
            v.push((
                "gpu_power",
                match (g.power_w, g.power_limit_w) {
                    (Some(p), Some(l)) if l > 0.0 => p / l,
                    _ => 0.0,
                },
            ));
            v.push(("gpu_temp", g.temp.unwrap_or(0.0)));
        }
        v
    }

    /// Jump animated values straight to their targets (e.g. on popup open).
    fn snap_anim(&mut self) {
        for (k, t) in self.targets() {
            self.anim.vals.insert(k, t);
        }
        self.anim.cores = self.snap.cpu.cores.clone();
    }

    fn step_anim(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.anim.last_frame).as_secs_f32().min(0.1);
        self.anim.last_frame = now;
        let k = 1.0 - (-dt / EASE_TAU).exp();
        for (key, target) in self.targets() {
            let v = self.anim.vals.entry(key).or_insert(target);
            *v += (target - *v) * k;
        }
        let tc = &self.snap.cpu.cores;
        if self.anim.cores.len() != tc.len() {
            self.anim.cores = tc.clone();
        }
        for (v, t) in self.anim.cores.iter_mut().zip(tc) {
            *v += (t - *v) * k;
        }
    }

    // ------------------------------------------------------------ graphs --

    /// Prepare a history for drawing over the configured range. Short
    /// windows are drawn sample-by-sample with sub-sample scrolling; long
    /// ones are bucketed and static.
    pub fn window(&self, h: &History, peak: bool) -> Window {
        let span = self.config.range.secs() as f32;
        let n = ((span * 1000.0) / self.config.interval_ms as f32).round().max(2.0) as usize;
        if n <= GRAPH_POINTS {
            Window { values: h.last_n(n + 1), slots: n, phase: self.phase(), span }
        } else {
            Window { values: h.window(n, GRAPH_POINTS, peak), slots: GRAPH_POINTS, phase: 1.0, span }
        }
    }

    /// Last `bars` samples for a panel sparkline (+1 so scrolling has a
    /// sample to slide out).
    pub fn spark(&self, h: &History, bars: usize) -> Vec<f32> {
        h.last_n(bars + 1)
    }
}

fn wants_procs(tab: Tab) -> bool {
    matches!(tab, Tab::Cpu | Tab::Memory | Tab::Gpu | Tab::Disks)
}

/// Replace personal details before anything is captured for screenshots.
fn sanitize(s: &mut Snapshot) {
    s.hostname = "cosmic".into();
    s.net.ipv4 = Some("192.168.1.20".into());
    s.net.ipv6 = None;
    s.net.mac = Some("a8:5e:45:12:34:56".into());
    s.net.iface = "enp5s0".into();
    // Daemon names sometimes embed peer addresses, e.g. "smbd[192.168.1.5]".
    s.procs.retain(|p| !p.name.contains('[') && !p.name.contains('/'));
}

impl App {
    fn apply_shot_step(&mut self, step: usize) {
        let (_, tab, page, variant) = SHOTS[step];
        self.tab = tab;
        self.page = page;
        self.expanded = if page == Page::Panel && tab == Tab::Settings { Some(Kind::Cpu) } else { None };
        let mut c = Config::default();
        if variant == 2 {
            c.item_mut(Kind::Cpu).mode = Mode::Cores;
            c.item_mut(Kind::Gpu).mode = Mode::Ring;
            c.item_mut(Kind::Memory).mode = Mode::Ring;
            c.panel_mono = true;
        }
        self.config = c;
    }

    /// A screenshot frame: the popup on its own card, or a panel strip.
    fn shot_view(&self, variant: u8) -> Element<'_, Message> {
        use cosmic::iced::{Color, Length};
        let style = |t: &cosmic::Theme| {
            let cos = t.cosmic();
            let on: Color = cos.background(false).on.into();
            cosmic::widget::container::Style {
                background: Some(Color::from(cos.background(false).base).into()),
                border: cosmic::iced::Border { radius: cos.corner_radii.radius_m.into(), width: 1.0, color: Color { a: 0.12, ..on } },
                text_color: Some(on),
                icon_color: Some(on),
                ..Default::default()
            }
        };
        let inner: Element<'_, Message> = if variant == 0 {
            widget::container(self.popup_view()).width(Length::Fixed(POPUP_WIDTH)).into()
        } else {
            widget::container(self.panel_preview()).padding([2, 10]).into()
        };
        widget::container(widget::container(inner).class(cosmic::theme::Container::custom(style)))
            .padding(16)
            .into()
    }
}
