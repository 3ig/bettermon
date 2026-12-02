use std::time::Duration;

use cosmic::app::{Core, Task};
use cosmic::iced::widget::text::{LineHeight, Style as TextStyle};
use cosmic::iced::widget::{column, row, stack};
use cosmic::iced::window::Id;
use cosmic::iced::{Alignment, Color, Length, Limits, Rectangle, Subscription};
use cosmic::iced::advanced::text::{Ellipsize, EllipsizeHeightLimit, Wrapping};
use cosmic::iced::widget::space::horizontal as horizontal_space;
use cosmic::surface::action::{app_popup, destroy_popup};
use cosmic::widget::{self, button, canvas, container, toggler};
use cosmic::{Element, Theme};

use crate::charts::{self, AreaGraph, Bar, CoreMeters, Dot, Level, MirrorGraph, Ring, Spark, with_alpha};
use crate::config::{Config, PanelStyle};
use crate::history::History;
use crate::sensors::{self, Sampler, Snapshot, fmt_bytes, fmt_rate, fmt_rate_short, fmt_uptime};

pub const APP_ID: &str = "io.github.bettermon.CosmicAppletBettermon";

const HISTORY: usize = 120;
const POPUP_WIDTH: f32 = 440.0;

// ---------------------------------------------------------------------------
// Palette
// ---------------------------------------------------------------------------

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a: 1.0 }
}
const CPU_USER: Color = rgb(0x4D, 0x9F, 0xFF);
const CPU_SYS: Color = rgb(0xFF, 0x5C, 0x7A);
const GPU: Color = rgb(0xB0, 0x7C, 0xFF);
const GPU_MEM: Color = rgb(0xF4, 0x72, 0xB6);
const MEM_APP: Color = rgb(0x34, 0xD3, 0x99);
const MEM_CACHE: Color = rgb(0xFB, 0xBF, 0x24);
const SWAP: Color = rgb(0xF4, 0x72, 0xB6);
const NET_DOWN: Color = rgb(0x22, 0xD3, 0xEE);
const NET_UP: Color = rgb(0xFB, 0x92, 0x3C);
const DISK_READ: Color = rgb(0x81, 0x8C, 0xF8);
const DISK_WRITE: Color = rgb(0xF8, 0x71, 0x71);

fn temp_color(t: f32) -> Color {
    match t {
        t if t < 50.0 => rgb(0x34, 0xD3, 0x99),
        t if t < 70.0 => rgb(0xFB, 0xBF, 0x24),
        t if t < 85.0 => rgb(0xFB, 0x92, 0x3C),
        _ => rgb(0xF8, 0x71, 0x71),
    }
}

fn load_color(v: f32) -> Color {
    match v {
        v if v < 0.6 => rgb(0x34, 0xD3, 0x99),
        v if v < 0.85 => rgb(0xFB, 0xBF, 0x24),
        _ => rgb(0xF8, 0x71, 0x71),
    }
}

// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Cpu,
    Gpu,
    Memory,
    Network,
    Disks,
    Sensors,
    Settings,
}

impl Tab {
    fn label(self) -> &'static str {
        match self {
            Tab::Cpu => "CPU",
            Tab::Gpu => "GPU",
            Tab::Memory => "Memory",
            Tab::Network => "Network",
            Tab::Disks => "Disks",
            Tab::Sensors => "Sensors",
            Tab::Settings => "",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Toggle {
    Cpu,
    Gpu,
    Mem,
    Net,
    Disk,
    Temp,
}

#[derive(Debug, Clone)]
pub enum Message {
    Tick,
    Open(Tab, Rectangle<i32>),
    PopupClosed(Id),
    SelectTab(Tab),
    Toggle(Toggle, bool),
    Style(PanelStyle),
    Interval(u64),
    OpenMonitor,
}

struct Histories {
    cpu_user: History,
    cpu_sys: History,
    cpu_total: History,
    gpu: History,
    gpu_vram: History,
    mem: History,
    swap: History,
    rx: History,
    tx: History,
    rd: History,
    wr: History,
}

impl Histories {
    fn new() -> Self {
        let h = || History::new(HISTORY);
        Self {
            cpu_user: h(),
            cpu_sys: h(),
            cpu_total: h(),
            gpu: h(),
            gpu_vram: h(),
            mem: h(),
            swap: h(),
            rx: h(),
            tx: h(),
            rd: h(),
            wr: h(),
        }
    }
}

pub struct App {
    core: Core,
    popup: Option<Id>,
    tab: Tab,
    config: Config,
    sampler: Sampler,
    snap: Snapshot,
    hist: Histories,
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
        let mut sampler = Sampler::new();
        let snap = sampler.sample(false);
        let mut app = App {
            core,
            popup: None,
            tab: Tab::Cpu,
            config: Config::load(),
            sampler,
            snap: Snapshot::default(),
            hist: Histories::new(),
        };
        app.ingest(snap);
        (app, Task::none())
    }

    fn on_close_requested(&self, id: Id) -> Option<Message> {
        Some(Message::PopupClosed(id))
    }

    fn subscription(&self) -> Subscription<Message> {
        cosmic::iced::time::every(Duration::from_millis(self.config.interval_ms)).map(|_| Message::Tick)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Tick => {
                let want_procs = self.popup.is_some() && matches!(self.tab, Tab::Cpu | Tab::Memory | Tab::Gpu);
                let snap = self.sampler.sample(want_procs);
                self.ingest(snap);
            }
            Message::Open(tab, anchor) => {
                if let Some(id) = self.popup.take() {
                    let same = self.tab == tab;
                    self.tab = tab;
                    let close = cosmic::task::message(cosmic::Action::Surface(destroy_popup(id)));
                    if same {
                        return close;
                    }
                    return close.chain(self.open_popup(anchor));
                }
                self.tab = tab;
                // Refresh process list immediately so the popup isn't empty.
                let snap = self.sampler.sample(true);
                self.ingest_procs_only(snap);
                return self.open_popup(anchor);
            }
            Message::PopupClosed(id) => {
                if self.popup == Some(id) {
                    self.popup = None;
                }
            }
            Message::SelectTab(tab) => {
                self.tab = tab;
                if matches!(tab, Tab::Cpu | Tab::Memory | Tab::Gpu) {
                    let snap = self.sampler.sample(true);
                    self.ingest_procs_only(snap);
                }
            }
            Message::Toggle(t, v) => {
                match t {
                    Toggle::Cpu => self.config.show_cpu = v,
                    Toggle::Gpu => self.config.show_gpu = v,
                    Toggle::Mem => self.config.show_mem = v,
                    Toggle::Net => self.config.show_net = v,
                    Toggle::Disk => self.config.show_disk = v,
                    Toggle::Temp => self.config.show_temp = v,
                }
                self.config.save();
            }
            Message::Style(s) => {
                self.config.style = s;
                self.config.save();
            }
            Message::Interval(ms) => {
                self.config.interval_ms = ms;
                self.config.save();
            }
            Message::OpenMonitor => {
                let _ = std::process::Command::new("cosmic-monitor").spawn();
                if let Some(id) = self.popup.take() {
                    return cosmic::task::message(cosmic::Action::Surface(destroy_popup(id)));
                }
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        self.panel_view()
    }

    fn view_window(&self, id: Id) -> Element<'_, Message> {
        if Some(id) != self.popup {
            return widget::text("").into();
        }
        let content = self.popup_view();
        self.core
            .applet
            .popup_container(content)
            .limits(
                Limits::NONE
                    .min_width(POPUP_WIDTH)
                    .max_width(POPUP_WIDTH)
                    .min_height(1.0)
                    .max_height(900.0),
            )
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
        if let Some(g) = &s.gpu {
            h.gpu.push(g.util);
            h.gpu_vram.push(if g.vram_total > 0 { g.vram_used as f32 / g.vram_total as f32 } else { 0.0 });
        }
        h.mem.push(s.mem.pressure());
        h.swap.push(if s.mem.swap_total > 0 { s.mem.swap_used as f32 / s.mem.swap_total as f32 } else { 0.0 });
        h.rx.push(s.net.rx_bps as f32);
        h.tx.push(s.net.tx_bps as f32);
        h.rd.push(s.disk.read_bps as f32);
        h.wr.push(s.disk.write_bps as f32);
        self.snap = s;
    }

    /// Used for out-of-band samples: keep everything but the histories in sync
    /// (rates would be skewed by the short interval, so keep the old ones).
    fn ingest_procs_only(&mut self, s: Snapshot) {
        self.snap.procs = s.procs;
    }

    fn open_popup(&mut self, anchor: Rectangle<i32>) -> Task<Message> {
        cosmic::task::message(cosmic::Action::Surface(app_popup::<App>(
            |_| Default::default(),
            move |state: &mut App| {
                let new_id = Id::unique();
                state.popup = Some(new_id);
                let mut s = state.core.applet.get_popup_settings(
                    state.core.main_window_id().unwrap(),
                    new_id,
                    None,
                    None,
                    None,
                );
                s.positioner.anchor_rect = anchor;
                s.positioner.size_limits = Limits::NONE
                    .min_width(POPUP_WIDTH)
                    .max_width(POPUP_WIDTH)
                    .min_height(1.0)
                    .max_height(900.0);
                s
            },
            None,
        )))
    }

    // =======================================================================
    // Panel
    // =======================================================================

    fn panel_view(&self) -> Element<'_, Message> {
        let horizontal = self.core.applet.is_horizontal();
        let (_, icon) = self.core.applet.suggested_size(true);
        let (pad_major, pad_minor) = self.core.applet.suggested_padding(true);
        let height = (icon + 2 * pad_minor) as f32;
        let stacked = height >= 30.0 && horizontal;
        let graph = self.config.style == PanelStyle::Graph && horizontal;
        let spark_h = (height - 2.0 * pad_minor as f32 - 2.0).max(10.0).min(22.0);

        let s = &self.snap;
        let c = &self.config;
        let mut items: Vec<Element<'_, Message>> = Vec::new();

        if c.show_cpu {
            let vis: Element<'_, Message> = if graph {
                canvas(Spark {
                    history: &self.hist.cpu_total,
                    second: None,
                    color: CPU_USER,
                    second_color: CPU_USER,
                    bars: 14,
                    max: Some(1.0),
                })
                .width(Length::Fixed(30.0))
                .height(Length::Fixed(spark_h))
                .into()
            } else {
                widget::Space::new().into()
            };
            items.push(self.segment(Tab::Cpu, vis, "CPU", vec![pct(s.cpu.total)], 30.0, stacked, horizontal, pad_major));
        }

        if c.show_gpu {
            if let Some(g) = &s.gpu {
                let vis: Element<'_, Message> = if graph {
                    canvas(Spark {
                        history: &self.hist.gpu,
                        second: None,
                        color: GPU,
                        second_color: GPU,
                        bars: 14,
                        max: Some(1.0),
                    })
                    .width(Length::Fixed(30.0))
                    .height(Length::Fixed(spark_h))
                    .into()
                } else {
                    widget::Space::new().into()
                };
                items.push(self.segment(Tab::Gpu, vis, "GPU", vec![pct(g.util)], 30.0, stacked, horizontal, pad_major));
            }
        }

        if c.show_mem {
            let p = s.mem.pressure();
            let vis: Element<'_, Message> = if graph {
                canvas(Level { value: p, color: MEM_APP })
                    .width(Length::Fixed(6.0))
                    .height(Length::Fixed(spark_h))
                    .into()
            } else {
                widget::Space::new().into()
            };
            items.push(self.segment(Tab::Memory, vis, "MEM", vec![pct(p)], 30.0, stacked, horizontal, pad_major));
        }

        if c.show_net {
            let vis: Element<'_, Message> = if graph {
                canvas(Spark {
                    history: &self.hist.tx,
                    second: Some(&self.hist.rx),
                    color: NET_UP,
                    second_color: NET_DOWN,
                    bars: 14,
                    max: None,
                })
                .width(Length::Fixed(30.0))
                .height(Length::Fixed(spark_h))
                .into()
            } else {
                widget::Space::new().into()
            };
            items.push(self.dual_segment(
                Tab::Network,
                vis,
                ("↑", fmt_rate_short(s.net.tx_bps), NET_UP),
                ("↓", fmt_rate_short(s.net.rx_bps), NET_DOWN),
                stacked,
                horizontal,
                pad_major,
            ));
        }

        if c.show_disk {
            let vis: Element<'_, Message> = if graph {
                canvas(Spark {
                    history: &self.hist.rd,
                    second: Some(&self.hist.wr),
                    color: DISK_READ,
                    second_color: DISK_WRITE,
                    bars: 14,
                    max: None,
                })
                .width(Length::Fixed(30.0))
                .height(Length::Fixed(spark_h))
                .into()
            } else {
                widget::Space::new().into()
            };
            items.push(self.dual_segment(
                Tab::Disks,
                vis,
                ("R", fmt_rate_short(s.disk.read_bps), DISK_READ),
                ("W", fmt_rate_short(s.disk.write_bps), DISK_WRITE),
                stacked,
                horizontal,
                pad_major,
            ));
        }

        if c.show_temp {
            let cpu_t = s.cpu.temp.map(|t| format!("{t:.0}°")).unwrap_or_else(|| "—".into());
            let gpu_t = s.gpu.as_ref().and_then(|g| g.temp);
            let seg = match gpu_t {
                Some(gt) => self.dual_segment(
                    Tab::Sensors,
                    widget::Space::new().into(),
                    ("CPU", cpu_t, s.cpu.temp.map(temp_color).unwrap_or(Color::WHITE)),
                    ("GPU", format!("{gt:.0}°"), temp_color(gt)),
                    stacked,
                    horizontal,
                    pad_major,
                ),
                None => self.segment(Tab::Sensors, widget::Space::new().into(), "TEMP", vec![cpu_t], 26.0, stacked, horizontal, pad_major),
            };
            items.push(seg);
        }

        if items.is_empty() {
            items.push(
                self.core
                    .applet
                    .icon_button("utilities-system-monitor-symbolic")
                    .on_press_with_rectangle(|offset, bounds| Message::Open(Tab::Cpu, anchor_rect(offset, bounds)))
                    .into(),
            );
        }

        let content: Element<'_, Message> = if horizontal {
            widget::row::with_children(items).spacing(2).align_y(Alignment::Center).into()
        } else {
            widget::column::with_children(items).spacing(2).align_x(Alignment::Center).into()
        };

        self.core.applet.autosize_window(content).into()
    }

    /// One panel item: optional visual + (label over value) or inline value.
    #[allow(clippy::too_many_arguments)]
    fn segment<'a>(
        &'a self,
        tab: Tab,
        visual: Element<'a, Message>,
        label: &'static str,
        values: Vec<String>,
        value_width: f32,
        stacked: bool,
        horizontal: bool,
        pad: u16,
    ) -> Element<'a, Message> {
        let value = values.join(" ");
        let text_part: Element<'a, Message> = if stacked {
            column![
                widget::text(label)
                    .size(8.5)
                    .font(cosmic::font::bold())
                    .line_height(LineHeight::Relative(1.0))
                    .class(cosmic::theme::Text::Custom(dim)),
                widget::text(value)
                    .size(12.5)
                    .font(cosmic::font::semibold())
                    .line_height(LineHeight::Relative(1.1)),
            ]
            .spacing(1)
            .width(Length::Fixed(value_width))
            .align_x(Alignment::Start)
            .into()
        } else if horizontal {
            row![
                widget::text(label)
                    .size(10)
                    .font(cosmic::font::bold())
                    .class(cosmic::theme::Text::Custom(dim)),
                widget::text(value).size(12.5).font(cosmic::font::semibold()),
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .into()
        } else {
            column![
                widget::text(label).size(8).font(cosmic::font::bold()).class(cosmic::theme::Text::Custom(dim)),
                widget::text(value).size(11).font(cosmic::font::semibold()),
            ]
            .align_x(Alignment::Center)
            .into()
        };
        self.segment_button(tab, row![visual, text_part].spacing(5).align_y(Alignment::Center).into(), horizontal, pad)
    }

    #[allow(clippy::too_many_arguments)]
    fn dual_segment<'a>(
        &'a self,
        tab: Tab,
        visual: Element<'a, Message>,
        top: (&'static str, String, Color),
        bottom: (&'static str, String, Color),
        stacked: bool,
        horizontal: bool,
        pad: u16,
    ) -> Element<'a, Message> {
        let line = |(tag, val, col): (&'static str, String, Color), size: f32| -> Element<'a, Message> {
            row![
                container(
                    widget::text(tag)
                        .size(size - 3.0)
                        .font(cosmic::font::bold())
                        .line_height(LineHeight::Relative(1.0))
                        .class(cosmic::theme::Text::Color(col))
                )
                .width(Length::Fixed(if tag.len() > 1 { 20.0 } else { 9.0 })),
                container(
                    widget::text(val)
                        .size(size)
                        .font(cosmic::font::semibold())
                        .line_height(LineHeight::Relative(1.0))
                )
                .width(Length::Fixed(if tag.len() > 1 { 24.0 } else { 34.0 }))
                .align_x(Alignment::End),
            ]
            .align_y(Alignment::Center)
            .into()
        };
        let text_part: Element<'a, Message> = if stacked || !horizontal {
            column![line(top, 10.5), line(bottom, 10.5)].spacing(2).into()
        } else {
            row![line(top, 12.0), line(bottom, 12.0)].spacing(6).align_y(Alignment::Center).into()
        };
        self.segment_button(tab, row![visual, text_part].spacing(5).align_y(Alignment::Center).into(), horizontal, pad)
    }

    fn segment_button<'a>(&'a self, tab: Tab, content: Element<'a, Message>, horizontal: bool, pad: u16) -> Element<'a, Message> {
        let (_, icon) = self.core.applet.suggested_size(true);
        let (_, pad_minor) = self.core.applet.suggested_padding(true);
        let active = self.popup.is_some() && self.tab == tab;
        let mut b = button::custom(container(content).center_y(Length::Fill))
            .padding(if horizontal { [0, pad.max(6)] } else { [pad, 0] })
            .class(if active {
                panel_button_style(true)
            } else {
                cosmic::theme::Button::AppletIcon
            })
            .on_press_with_rectangle(move |offset, bounds| Message::Open(tab, anchor_rect(offset, bounds)));
        if horizontal {
            b = b.height(Length::Fixed((icon + 2 * pad_minor) as f32));
        }
        b.into()
    }

    // =======================================================================
    // Popup
    // =======================================================================

    fn popup_view(&self) -> Element<'_, Message> {
        let body: Element<'_, Message> = match self.tab {
            Tab::Cpu => self.cpu_tab(),
            Tab::Gpu => self.gpu_tab(),
            Tab::Memory => self.mem_tab(),
            Tab::Network => self.net_tab(),
            Tab::Disks => self.disk_tab(),
            Tab::Sensors => self.sensors_tab(),
            Tab::Settings => self.settings_tab(),
        };

        let footer = row![
            widget::text(format!("{} · up {}", self.snap.hostname, fmt_uptime(self.snap.uptime_secs)))
                .size(11)
                .class(cosmic::theme::Text::Custom(dim)),
            horizontal_space(),
            button::text("System Monitor")
                .trailing_icon(widget::icon::from_name("go-next-symbolic").size(12))
                .on_press(Message::OpenMonitor),
        ]
        .align_y(Alignment::Center);

        column![
            self.tab_bar(),
            widget::scrollable(container(body).padding([0, 2]))
                .height(Length::Shrink),
            footer,
        ]
        .spacing(12)
        .padding(14)
        .into()
    }

    fn tab_bar(&self) -> Element<'_, Message> {
        let mut tabs = vec![Tab::Cpu];
        if self.snap.gpu.is_some() {
            tabs.push(Tab::Gpu);
        }
        tabs.extend([Tab::Memory, Tab::Network, Tab::Disks, Tab::Sensors]);
        let mut r = widget::row::with_capacity(tabs.len() + 1).spacing(2);
        for t in tabs {
            let active = self.tab == t;
            r = r.push(
                button::custom(
                    widget::text(t.label())
                        .size(12)
                        .font(if active { cosmic::font::semibold() } else { cosmic::font::default() })
                        .center()
                        .width(Length::Fill),
                )
                .width(Length::Fill)
                .padding([6, 4])
                .class(tab_style(active))
                .on_press(Message::SelectTab(t)),
            );
        }
        let gear_active = self.tab == Tab::Settings;
        r = r.push(
            button::custom(widget::icon::from_name("emblem-system-symbolic").size(14))
                .padding([6, 8])
                .class(tab_style(gear_active))
                .on_press(Message::SelectTab(Tab::Settings)),
        );
        container(r)
            .padding(3)
            .class(cosmic::theme::Container::custom(|t| {
                let on: Color = t.cosmic().background(false).on.into();
                container::Style {
                    background: Some(with_alpha(on, 0.06).into()),
                    border: cosmic::iced::Border {
                        radius: t.cosmic().corner_radii.radius_m.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }
            }))
            .into()
    }

    // ---------------------------------------------------------------- CPU --

    fn cpu_tab(&self) -> Element<'_, Message> {
        let c = &self.snap.cpu;
        let idle = (1.0 - c.total).max(0.0);

        let graph = canvas(AreaGraph {
            series: vec![(&self.hist.cpu_sys, CPU_SYS), (&self.hist.cpu_user, CPU_USER)],
            stacked: true,
            max: Some(1.0),
            grid: true,
            line: 1.5,
        })
        .width(Length::Fill)
        .height(Length::Fixed(110.0));

        let hero = card(column![
            header(
                "Processor",
                &c.model,
                big_value(pct(c.total)),
            ),
            graph,
            row![
                legend(CPU_USER, "User", pct(c.user)),
                legend(CPU_SYS, "System", pct(c.system)),
                legend(with_alpha(Color::WHITE, 0.25), "Idle", pct(idle)),
            ]
            .spacing(16),
        ]
        .spacing(12));

        let threads = c.cores.len();
        let cores = card(column![
            row![
                section_title("Cores"),
                horizontal_space(),
                caption(format!(
                    "{} cores · {} threads",
                    if c.physical_cores > 0 { c.physical_cores } else { threads },
                    threads
                )),
            ]
            .align_y(Alignment::Center),
            canvas(CoreMeters { values: c.cores.clone(), color: CPU_USER })
                .width(Length::Fill)
                .height(Length::Fixed(54.0)),
        ]
        .spacing(10));

        let stats = card(stat_grid(vec![
            ("Frequency", format!("{:.2} GHz", c.freq_mhz / 1000.0)),
            ("Max boost", if c.max_freq_mhz > 0.0 { format!("{:.2} GHz", c.max_freq_mhz / 1000.0) } else { "—".into() }),
            ("Temperature", c.temp.map(|t| format!("{t:.0} °C")).unwrap_or_else(|| "—".into())),
            ("Load 1m", format!("{:.2}", c.load.0)),
            ("Load 5m", format!("{:.2}", c.load.1)),
            ("Load 15m", format!("{:.2}", c.load.2)),
        ]));

        let mut procs = self.snap.procs.clone();
        procs.sort_by(|a, b| b.cpu.partial_cmp(&a.cpu).unwrap_or(std::cmp::Ordering::Equal));
        let top = card(proc_list(
            "Top Processes",
            procs.iter().take(6).map(|p| (p.name.clone(), p.cpu.min(1.0), pct_precise(p.cpu))).collect(),
            CPU_USER,
        ));

        column![hero, cores, stats, top].spacing(10).into()
    }

    // ---------------------------------------------------------------- GPU --

    fn gpu_tab(&self) -> Element<'_, Message> {
        let Some(g) = &self.snap.gpu else {
            return card(caption("No supported GPU found (NVIDIA NVML not available).".into())).into();
        };
        let vram = if g.vram_total > 0 { g.vram_used as f32 / g.vram_total as f32 } else { 0.0 };
        let graph = canvas(AreaGraph {
            series: vec![(&self.hist.gpu, GPU), (&self.hist.gpu_vram, GPU_MEM)],
            stacked: false,
            max: Some(1.0),
            grid: true,
            line: 1.5,
        })
        .width(Length::Fill)
        .height(Length::Fixed(110.0));

        let hero = card(column![
            header("Graphics", &g.name, big_value(pct(g.util))),
            graph,
            row![
                legend(GPU, "Utilization", pct(g.util)),
                legend(GPU_MEM, "VRAM", pct(vram)),
                legend(rgb(0x94, 0xA3, 0xB8), "Mem bus", pct(g.mem_util)),
            ]
            .spacing(16),
        ]
        .spacing(12));

        let power_frac = match (g.power_w, g.power_limit_w) {
            (Some(p), Some(l)) if l > 0.0 => p / l,
            _ => 0.0,
        };
        let temp = g.temp.unwrap_or(0.0);
        let gauges = card(
            row![
                gauge(
                    vec![(vram, GPU_MEM)],
                    pct(vram),
                    "VRAM",
                    format!("{} / {}", fmt_bytes(g.vram_used), fmt_bytes(g.vram_total)),
                ),
                gauge(
                    vec![(power_frac, rgb(0xFB, 0xBF, 0x24))],
                    g.power_w.map(|p| format!("{p:.0}W")).unwrap_or_else(|| "—".into()),
                    "Power",
                    g.power_limit_w.map(|l| format!("limit {l:.0} W")).unwrap_or_default(),
                ),
                gauge(
                    vec![(temp / 100.0, temp_color(temp))],
                    g.temp.map(|t| format!("{t:.0}°")).unwrap_or_else(|| "—".into()),
                    "Temp",
                    g.fan_pct.map(|f| format!("fan {f}%")).unwrap_or_default(),
                ),
            ]
            .spacing(8),
        );

        let stats = card(stat_grid(vec![
            ("Core clock", g.clock_mhz.map(|c| format!("{c} MHz")).unwrap_or_else(|| "—".into())),
            ("Max clock", g.max_clock_mhz.map(|c| format!("{c} MHz")).unwrap_or_else(|| "—".into())),
            ("Memory clock", g.mem_clock_mhz.map(|c| format!("{c} MHz")).unwrap_or_else(|| "—".into())),
            ("Fan", g.fan_pct.map(|f| format!("{f}%")).unwrap_or_else(|| "—".into())),
            ("Encoder", g.encoder.map(pct).unwrap_or_else(|| "—".into())),
            ("VRAM free", fmt_bytes(g.vram_total.saturating_sub(g.vram_used))),
        ]));

        column![hero, gauges, stats].spacing(10).into()
    }

    // ------------------------------------------------------------- Memory --

    fn mem_tab(&self) -> Element<'_, Message> {
        let m = &self.snap.mem;
        let t = m.total.max(1) as f32;
        let app = m.app as f32 / t;
        let cache = m.cache as f32 / t;

        let ring = stack![
            canvas(Ring { segments: vec![(app, MEM_APP), (cache, MEM_CACHE)], thickness: 12.0 })
                .width(Length::Fixed(118.0))
                .height(Length::Fixed(118.0)),
            container(
                column![
                    widget::text(pct(m.pressure())).size(24).font(cosmic::font::semibold()),
                    caption("pressure".into()),
                ]
                .align_x(Alignment::Center)
            )
            .center(Length::Fixed(118.0)),
        ];

        let legend_col = column![
            legend_row(MEM_APP, "App memory", fmt_bytes(m.app)),
            legend_row(MEM_CACHE, "Cached", fmt_bytes(m.cache)),
            legend_row(with_alpha(Color::WHITE, 0.25), "Free", fmt_bytes(m.free)),
            widget::divider::horizontal::light(),
            legend_row(Color::TRANSPARENT, "Total", fmt_bytes(m.total)),
            legend_row(Color::TRANSPARENT, "Available", fmt_bytes(m.available)),
        ]
        .spacing(7)
        .width(Length::Fill);

        let hero = card(column![
            header("Memory", &format!("{} installed", fmt_bytes(m.total)), big_value(pct(m.pressure()))),
            row![ring, legend_col].spacing(18).align_y(Alignment::Center),
            canvas(AreaGraph {
                series: vec![(&self.hist.mem, MEM_APP)],
                stacked: false,
                max: Some(1.0),
                grid: true,
                line: 1.5,
            })
            .width(Length::Fill)
            .height(Length::Fixed(64.0)),
        ]
        .spacing(14));

        let swap_frac = if m.swap_total > 0 { m.swap_used as f32 / m.swap_total as f32 } else { 0.0 };
        let swap = card(column![
            row![
                section_title("Swap"),
                horizontal_space(),
                caption(format!("{} of {}", fmt_bytes(m.swap_used), fmt_bytes(m.swap_total))),
            ]
            .align_y(Alignment::Center),
            canvas(Bar { segments: vec![(swap_frac, SWAP)] })
                .width(Length::Fill)
                .height(Length::Fixed(8.0)),
        ]
        .spacing(10));

        let mut procs = self.snap.procs.clone();
        procs.sort_by(|a, b| b.mem.cmp(&a.mem));
        let top = card(proc_list(
            "Top Processes",
            procs
                .iter()
                .take(6)
                .map(|p| (p.name.clone(), p.mem as f32 / t, fmt_bytes(p.mem)))
                .collect(),
            MEM_APP,
        ));

        column![hero, swap, top].spacing(10).into()
    }

    // ------------------------------------------------------------ Network --

    fn net_tab(&self) -> Element<'_, Message> {
        let n = &self.snap.net;
        let rate = |label: &'static str, arrow: &'static str, v: f64, col: Color, peak: f32| -> Element<'_, Message> {
            column![
                row![
                    widget::text(arrow).size(13).font(cosmic::font::bold()).class(cosmic::theme::Text::Color(col)),
                    caption(label.into()),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                widget::text(fmt_rate(v)).size(22).font(cosmic::font::semibold()),
                caption(format!("peak {}", fmt_rate(peak as f64))),
            ]
            .spacing(2)
            .width(Length::Fill)
            .into()
        };
        let sub = match n.link_mbps {
            Some(s) if s >= 1000 => format!("{} · {} Gbps", n.iface, s / 1000),
            Some(s) => format!("{} · {} Mbps", n.iface, s),
            None => n.iface.clone(),
        };
        let hero = card(column![
            header("Network", &sub, widget::Space::new().into()),
            row![
                rate("Download", "↓", n.rx_bps, NET_DOWN, self.hist.rx.max()),
                rate("Upload", "↑", n.tx_bps, NET_UP, self.hist.tx.max()),
            ],
            canvas(MirrorGraph { up: (&self.hist.rx, NET_DOWN), down: (&self.hist.tx, NET_UP), line: 1.5 })
                .width(Length::Fill)
                .height(Length::Fixed(120.0)),
        ]
        .spacing(12));

        let details = card(stat_list(vec![
            ("IPv4", n.ipv4.clone().unwrap_or_else(|| "—".into())),
            ("IPv6", n.ipv6.clone().unwrap_or_else(|| "—".into())),
            ("MAC", n.mac.clone().unwrap_or_else(|| "—".into())),
            ("Received since boot", fmt_bytes(n.rx_total)),
            ("Sent since boot", fmt_bytes(n.tx_total)),
        ]));

        column![hero, details].spacing(10).into()
    }

    // -------------------------------------------------------------- Disks --

    fn disk_tab(&self) -> Element<'_, Message> {
        let d = &self.snap.disk;
        let io = card(column![
            header("Disk Activity", "all physical disks", widget::Space::new().into()),
            row![
                column![
                    row![widget::canvas(Dot(DISK_READ)).width(8).height(8), caption("Read".into())]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    widget::text(fmt_rate(d.read_bps)).size(22).font(cosmic::font::semibold()),
                ]
                .spacing(2)
                .width(Length::Fill),
                column![
                    row![widget::canvas(Dot(DISK_WRITE)).width(8).height(8), caption("Write".into())]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    widget::text(fmt_rate(d.write_bps)).size(22).font(cosmic::font::semibold()),
                ]
                .spacing(2)
                .width(Length::Fill),
            ],
            canvas(MirrorGraph { up: (&self.hist.rd, DISK_READ), down: (&self.hist.wr, DISK_WRITE), line: 1.5 })
                .width(Length::Fill)
                .height(Length::Fixed(100.0)),
        ]
        .spacing(12));

        let mut vols = widget::column::with_capacity(d.volumes.len() + 1).spacing(16);
        vols = vols.push(section_title("Volumes"));
        for v in &d.volumes {
            let used = v.total.saturating_sub(v.available);
            let frac = used as f32 / v.total.max(1) as f32;
            vols = vols.push(
                column![
                    row![
                        widget::icon::from_name(if v.removable { "drive-removable-media-symbolic" } else { "drive-harddisk-symbolic" })
                            .size(16),
                        column![
                            widget::text(v.name.clone()).size(13).font(cosmic::font::semibold()),
                            caption(format!("{} · {}", v.mount, v.fs)),
                        ],
                        horizontal_space(),
                        column![
                            widget::text(format!("{} free", fmt_bytes(v.available))).size(13).font(cosmic::font::semibold()),
                            caption(format!("{} of {}", fmt_bytes(used), fmt_bytes(v.total))),
                        ]
                        .align_x(Alignment::End),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                    canvas(Bar { segments: vec![(frac, load_color(frac))] })
                        .width(Length::Fill)
                        .height(Length::Fixed(6.0)),
                ]
                .spacing(8),
            );
        }

        column![io, card(vols)].spacing(10).into()
    }

    // ------------------------------------------------------------ Sensors --

    fn sensors_tab(&self) -> Element<'_, Message> {
        let mut groups: Vec<(String, Vec<&sensors::TempReading>)> = Vec::new();
        for t in &self.snap.temps {
            match groups.iter_mut().find(|(g, _)| *g == t.group) {
                Some((_, v)) => v.push(t),
                None => groups.push((t.group.clone(), vec![t])),
            }
        }
        let order = ["CPU", "GPU", "Storage", "Motherboard", "System", "Network", "Other"];
        groups.sort_by_key(|(g, _)| order.iter().position(|o| o == g).unwrap_or(99));

        let mut col = widget::column::with_capacity(groups.len() + 1).spacing(10);
        for (g, items) in groups {
            let mut c = widget::column::with_capacity(items.len() + 1).spacing(12).push(section_title_owned(g));
            for t in items {
                let scale = t.crit.or(t.high).unwrap_or(100.0).max(t.value);
                c = c.push(
                    row![
                        widget::text(t.label.clone())
                            .size(13)
                            .wrapping(Wrapping::None)
                            .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)))
                            .width(Length::FillPortion(5)),
                        canvas(Bar { segments: vec![(t.value / scale, temp_color(t.value))] })
                            .width(Length::FillPortion(4))
                            .height(Length::Fixed(6.0)),
                        container(widget::text(format!("{:.0} °C", t.value)).size(13).font(cosmic::font::semibold()))
                            .width(Length::Fixed(52.0))
                            .align_x(Alignment::End),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                );
            }
            col = col.push(card(c));
        }

        if !self.snap.fans.is_empty() {
            let mut c = widget::column::with_capacity(self.snap.fans.len() + 1).spacing(12).push(section_title("Fans"));
            for f in &self.snap.fans {
                let v = match (f.rpm, f.pct) {
                    (Some(r), _) => format!("{r} RPM"),
                    (None, Some(p)) => format!("{p}%"),
                    _ => "—".into(),
                };
                let frac = f.pct.map(|p| p as f32 / 100.0).or(f.rpm.map(|r| r as f32 / 3000.0)).unwrap_or(0.0);
                c = c.push(
                    row![
                        widget::text(f.label.clone()).size(13).width(Length::FillPortion(5)),
                        canvas(Bar { segments: vec![(frac, rgb(0x60, 0xA5, 0xFA))] })
                            .width(Length::FillPortion(4))
                            .height(Length::Fixed(6.0)),
                        container(widget::text(v).size(13).font(cosmic::font::semibold()))
                            .width(Length::Fixed(72.0))
                            .align_x(Alignment::End),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                );
            }
            col = col.push(card(c));
        }
        col.into()
    }

    // ----------------------------------------------------------- Settings --

    fn settings_tab(&self) -> Element<'_, Message> {
        let c = &self.config;
        let item = |label: &'static str, desc: &'static str, on: bool, t: Toggle| -> Element<'_, Message> {
            row![
                column![widget::text(label).size(13), caption(desc.into())].spacing(1),
                horizontal_space(),
                toggler(on).on_toggle(move |v| Message::Toggle(t, v)),
            ]
            .align_y(Alignment::Center)
            .into()
        };
        let show = card(
            column![
                section_title("Show in panel"),
                item("CPU", "Usage graph and percentage", c.show_cpu, Toggle::Cpu),
                item("GPU", "Utilization graph and percentage", c.show_gpu, Toggle::Gpu),
                item("Memory", "Memory pressure", c.show_mem, Toggle::Mem),
                item("Network", "Upload and download rates", c.show_net, Toggle::Net),
                item("Disk", "Read and write rates", c.show_disk, Toggle::Disk),
                item("Temperatures", "CPU and GPU temperature", c.show_temp, Toggle::Temp),
            ]
            .spacing(14),
        );

        let seg = |label: &'static str, active: bool, msg: Message| -> Element<'_, Message> {
            button::custom(widget::text(label).size(12).center().width(Length::Fill))
                .width(Length::Fill)
                .padding([6, 4])
                .class(tab_style(active))
                .on_press(msg)
                .into()
        };
        let segmented = |items: Vec<Element<'static, Message>>| -> Element<'static, Message> {
            container(widget::row::with_children(items).spacing(2))
                .padding(3)
                .class(cosmic::theme::Container::custom(|t| {
                    let on: Color = t.cosmic().background(false).on.into();
                    container::Style {
                        background: Some(with_alpha(on, 0.06).into()),
                        border: cosmic::iced::Border { radius: t.cosmic().corner_radii.radius_m.into(), ..Default::default() },
                        ..Default::default()
                    }
                }))
                .into()
        };
        let look = card(
            column![
                section_title("Appearance"),
                caption("Panel style".into()),
                segmented(vec![
                    seg("Graphs", c.style == PanelStyle::Graph, Message::Style(PanelStyle::Graph)),
                    seg("Text only", c.style == PanelStyle::Text, Message::Style(PanelStyle::Text)),
                ]),
                caption("Update interval".into()),
                segmented(vec![
                    seg("0.5 s", c.interval_ms == 500, Message::Interval(500)),
                    seg("1 s", c.interval_ms == 1000, Message::Interval(1000)),
                    seg("2 s", c.interval_ms == 2000, Message::Interval(2000)),
                    seg("5 s", c.interval_ms == 5000, Message::Interval(5000)),
                ]),
            ]
            .spacing(10),
        );

        let about = card(stat_list(vec![
            ("Host", self.snap.hostname.clone()),
            ("System", self.snap.os.clone()),
            ("Kernel", self.snap.kernel.clone()),
            ("Uptime", fmt_uptime(self.snap.uptime_secs)),
        ]));

        column![show, look, about].spacing(10).into()
    }
}

// ===========================================================================
// UI helpers
// ===========================================================================

fn anchor_rect(offset: cosmic::iced::Vector, bounds: Rectangle) -> Rectangle<i32> {
    Rectangle {
        x: (bounds.x - offset.x) as i32,
        y: (bounds.y - offset.y) as i32,
        width: bounds.width as i32,
        height: bounds.height as i32,
    }
}

fn pct(v: f32) -> String {
    format!("{:.0}%", (v * 100.0).clamp(0.0, 100.0))
}

fn pct_precise(v: f32) -> String {
    let p = v * 100.0;
    if p < 10.0 { format!("{p:.1}%") } else { format!("{p:.0}%") }
}

fn dim(t: &Theme) -> TextStyle {
    let on: Color = t.cosmic().background(false).on.into();
    TextStyle { color: Some(with_alpha(on, 0.6)), selected_fill: Color::TRANSPARENT, selected_text_color: None }
}

fn caption<'a>(s: String) -> Element<'a, Message> {
    widget::text(s).size(11).class(cosmic::theme::Text::Custom(dim)).into()
}

fn section_title<'a>(s: &'static str) -> Element<'a, Message> {
    widget::text(s).size(13).font(cosmic::font::semibold()).into()
}

fn section_title_owned<'a>(s: String) -> Element<'a, Message> {
    widget::text(s).size(13).font(cosmic::font::semibold()).into()
}

fn big_value<'a>(s: String) -> Element<'a, Message> {
    widget::text(s).size(30).font(cosmic::font::semibold()).line_height(LineHeight::Relative(1.0)).into()
}

fn header<'a>(title: &'static str, subtitle: &str, right: Element<'a, Message>) -> Element<'a, Message> {
    row![
        column![
            widget::text(title).size(16).font(cosmic::font::bold()),
            widget::text(subtitle.to_string())
                .size(11)
                .wrapping(Wrapping::None)
                .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)))
                .class(cosmic::theme::Text::Custom(dim)),
        ]
        .spacing(1)
        .width(Length::Fill),
        right,
    ]
    .align_y(Alignment::Center)
    .into()
}

fn card<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(content)
        .padding(14)
        .width(Length::Fill)
        .class(cosmic::theme::Container::custom(|t| {
            let cos = t.cosmic();
            let on: Color = cos.background(false).on.into();
            container::Style {
                background: Some(with_alpha(on, 0.045).into()),
                border: cosmic::iced::Border {
                    radius: cos.corner_radii.radius_m.into(),
                    width: 1.0,
                    color: with_alpha(on, 0.06),
                },
                ..Default::default()
            }
        }))
        .into()
}

fn legend<'a>(color: Color, label: &'static str, value: String) -> Element<'a, Message> {
    row![
        canvas(Dot(color)).width(Length::Fixed(8.0)).height(Length::Fixed(8.0)),
        widget::text(label).size(11).class(cosmic::theme::Text::Custom(dim)),
        widget::text(value).size(11).font(cosmic::font::semibold()),
    ]
    .spacing(5)
    .align_y(Alignment::Center)
    .into()
}

fn legend_row<'a>(color: Color, label: &'static str, value: String) -> Element<'a, Message> {
    row![
        canvas(Dot(color)).width(Length::Fixed(8.0)).height(Length::Fixed(8.0)),
        widget::text(label).size(12).class(cosmic::theme::Text::Custom(dim)),
        horizontal_space(),
        widget::text(value).size(12).font(cosmic::font::semibold()),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

fn stat_grid<'a>(items: Vec<(&'static str, String)>) -> Element<'a, Message> {
    let mut rows = widget::column::with_capacity(items.len().div_ceil(3)).spacing(12);
    for chunk in items.chunks(3) {
        let mut r = widget::row::with_capacity(3);
        for (label, value) in chunk {
            r = r.push(
                column![
                    widget::text(*label).size(11).class(cosmic::theme::Text::Custom(dim)),
                    widget::text(value.clone()).size(14).font(cosmic::font::semibold()),
                ]
                .spacing(2)
                .width(Length::Fill),
            );
        }
        rows = rows.push(r);
    }
    rows.into()
}

fn stat_list<'a>(items: Vec<(&'static str, String)>) -> Element<'a, Message> {
    let mut col = widget::column::with_capacity(items.len()).spacing(10);
    for (label, value) in items {
        col = col.push(
            row![
                widget::text(label).size(12).class(cosmic::theme::Text::Custom(dim)),
                horizontal_space(),
                widget::text(value)
                    .size(12)
                    .font(cosmic::font::semibold())
                    .wrapping(Wrapping::None)
                    .ellipsize(Ellipsize::Middle(EllipsizeHeightLimit::Lines(1))),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        );
    }
    col.into()
}

fn proc_list<'a>(title: &'static str, items: Vec<(String, f32, String)>, color: Color) -> Element<'a, Message> {
    let max = items.iter().map(|i| i.1).fold(0.0f32, f32::max).max(0.01);
    let mut col = widget::column::with_capacity(items.len() + 1).spacing(10).push(section_title(title));
    if items.is_empty() {
        col = col.push(caption("Collecting…".into()));
    }
    for (name, frac, value) in items {
        col = col.push(
            row![
                widget::text(name)
                    .size(12)
                    .wrapping(Wrapping::None)
                    .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)))
                    .width(Length::Fill),
                canvas(Bar { segments: vec![(frac / max, with_alpha(color, 0.85))] })
                    .width(Length::Fixed(70.0))
                    .height(Length::Fixed(4.0)),
                container(widget::text(value).size(12).font(cosmic::font::semibold()))
                    .width(Length::Fixed(64.0))
                    .align_x(Alignment::End),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        );
    }
    col.into()
}

fn gauge<'a>(segments: Vec<(f32, Color)>, center: String, label: &'static str, sub: String) -> Element<'a, Message> {
    const S: f32 = 82.0;
    column![
        stack![
            canvas(Ring { segments, thickness: 8.0 }).width(Length::Fixed(S)).height(Length::Fixed(S)),
            container(widget::text(center).size(15).font(cosmic::font::semibold())).center(Length::Fixed(S)),
        ],
        widget::text(label).size(12).font(cosmic::font::semibold()),
        caption(sub),
    ]
    .spacing(3)
    .align_x(Alignment::Center)
    .width(Length::Fill)
    .into()
}

fn tab_style(active: bool) -> cosmic::theme::Button {
    let style = move |hover: bool, t: &Theme| {
        let cos = t.cosmic();
        let on: Color = cos.background(false).on.into();
        let mut s = button::Style::new();
        s.border_radius = cos.corner_radii.radius_s.into();
        if active {
            s.background = Some(Color::from(cos.background(false).base).into());
            s.text_color = Some(on);
            s.icon_color = Some(on);
            s.shadow_offset = cosmic::iced::Vector::new(0.0, 1.0);
            s.border_width = 1.0;
            s.border_color = with_alpha(on, 0.08);
        } else {
            s.background = if hover { Some(with_alpha(on, 0.06).into()) } else { None };
            s.text_color = Some(with_alpha(on, 0.72));
            s.icon_color = Some(with_alpha(on, 0.72));
        }
        s
    };
    cosmic::theme::Button::Custom {
        active: Box::new(move |_, t| style(false, t)),
        disabled: Box::new(move |t| style(false, t)),
        hovered: Box::new(move |_, t| style(true, t)),
        pressed: Box::new(move |_, t| style(true, t)),
    }
}

fn panel_button_style(_active: bool) -> cosmic::theme::Button {
    let style = |t: &Theme| {
        let cos = t.cosmic();
        let on: Color = cos.background(false).on.into();
        let mut s = button::Style::new();
        s.border_radius = cos.corner_radii.radius_s.into();
        s.background = Some(with_alpha(on, 0.12).into());
        s.text_color = Some(on);
        s.icon_color = Some(on);
        s
    };
    cosmic::theme::Button::Custom {
        active: Box::new(move |_, t| style(t)),
        disabled: Box::new(move |t| style(t)),
        hovered: Box::new(move |_, t| style(t)),
        pressed: Box::new(move |_, t| style(t)),
    }
}

#[allow(dead_code)]
fn _unused(_: charts::Spark) {}
