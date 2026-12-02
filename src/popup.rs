//! The dropdown: tab bar, overview dashboard and detail tabs.

use cosmic::iced::advanced::text::{Ellipsize, EllipsizeHeightLimit, Wrapping};
use cosmic::iced::widget::space::horizontal as hspace;
use cosmic::iced::widget::{column, row, stack};
use cosmic::iced::{Alignment, Color, Length};
use cosmic::widget::{self, button, canvas, container};
use cosmic::Element;

use crate::app::{App, Message, Tab};
use crate::charts::{CoreMeters, Graph, Ring, Series, with_alpha};
use crate::config::{Range, Role};
use crate::history::History;
use crate::palette::{load_color, rgb, temp_color};
use crate::power::{Status, SystemBattery, fmt_duration};
use crate::sensors::{TempReading, fmt_bytes, fmt_uptime};
use crate::ui::*;

pub fn pct(v: f32) -> String {
    format!("{:.0}%", (v * 100.0).clamp(0.0, 100.0))
}

fn pct_precise(v: f32) -> String {
    let p = v * 100.0;
    if p < 10.0 { format!("{p:.1}%") } else { format!("{p:.0}%") }
}

const NEUTRAL: Color = rgb(0x94, 0xA3, 0xB8);

impl App {
    pub fn popup_view(&self) -> Element<'_, Message> {
        let body: Element<'_, Message> = match self.tab {
            Tab::Overview => self.overview_tab(),
            Tab::Cpu => self.cpu_tab(),
            Tab::Gpu => self.gpu_tab(),
            Tab::Memory => self.mem_tab(),
            Tab::Network => self.net_tab(),
            Tab::Disks => self.disk_tab(),
            Tab::Sensors => self.sensors_tab(),
            Tab::Battery => self.battery_tab(),
            Tab::Settings => self.settings_tab(),
        };

        let footer = row![
            widget::text(format!("{}  ·  up {}", self.snap.hostname, fmt_uptime(self.snap.uptime_secs)))
                .size(11)
                .class(cosmic::theme::Text::Custom(dim)),
            hspace(),
            button::text(self.monitor_label())
                .trailing_icon(widget::icon::from_name("go-next-symbolic").size(12))
                .on_press(Message::OpenMonitor),
        ]
        .align_y(Alignment::Center);

        column![
            self.tab_bar(),
            widget::scrollable(container(body).padding([0, 4])).height(Length::Shrink),
            footer,
        ]
        .spacing(12)
        .padding(14)
        .into()
    }

    fn tab_bar(&self) -> Element<'_, Message> {
        let mut tabs = vec![Tab::Cpu];
        if self.gpu().is_some() {
            tabs.push(Tab::Gpu);
        }
        tabs.extend([Tab::Memory, Tab::Network, Tab::Disks, Tab::Sensors]);
        if self.snap.power.main().is_some() {
            tabs.push(Tab::Battery);
        }
        // Keep everything on one line when there are many tabs.
        let tab_text = if tabs.len() > 6 { 11.0 } else { 12.0 };
        let label = |t: Tab| match t {
            Tab::Cpu => "CPU",
            Tab::Gpu => "GPU",
            Tab::Memory => "Memory",
            Tab::Network => "Network",
            Tab::Disks => "Disks",
            Tab::Sensors => "Sensors",
            Tab::Battery => "Battery",
            _ => "",
        };
        let icon_tab = |icon: &'static str, t: Tab| {
            button::custom(widget::icon::from_name(icon).size(14))
                .padding([6, 9])
                .class(seg_style(self.tab == t))
                .on_press(Message::SelectTab(t))
        };
        let mut r = widget::row::with_capacity(tabs.len() + 2).spacing(2).push(icon_tab("view-grid-symbolic", Tab::Overview));
        for t in tabs {
            let active = self.tab == t;
            r = r.push(
                button::custom(
                    widget::text(label(t))
                        .size(tab_text)
                        .wrapping(Wrapping::None)
                        .font(if active { cosmic::font::semibold() } else { cosmic::font::default() })
                        .center()
                        .width(Length::Fill),
                )
                .width(Length::Fill)
                .padding([6, 2])
                .class(seg_style(active))
                .on_press(Message::SelectTab(t)),
            );
        }
        r = r.push(icon_tab("emblem-system-symbolic", Tab::Settings));
        container(r)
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
    }

    // ------------------------------------------------------------ graphs --

    #[allow(clippy::too_many_arguments)]
    fn graph<'a>(
        &'a self,
        series: Vec<(&History, Color, &'static str)>,
        stacked: bool,
        mirror: bool,
        max: Option<f32>,
        peak: bool,
        height: f32,
        fmt: Box<dyn Fn(f32) -> String>,
    ) -> Element<'a, Message> {
        let mut slots = 2;
        let mut phase = 1.0;
        let mut span = 60.0;
        let series = series
            .into_iter()
            .map(|(h, color, label)| {
                let w = self.window(h, peak);
                slots = w.slots;
                phase = w.phase;
                span = w.span;
                Series { values: w.values, color, label }
            })
            .collect();
        canvas(Graph { series, stacked, mirror, max, slots, span_secs: span, phase, fmt })
            .width(Length::Fill)
            .height(Length::Fixed(height))
            .into()
    }

    fn range_picker(&self) -> Element<'_, Message> {
        mini_segmented(
            Range::ALL
                .iter()
                .map(|r| (r.name().to_string(), self.config.range == *r, Message::Range(*r)))
                .collect(),
        )
    }

    fn rate_fmt(&self) -> Box<dyn Fn(f32) -> String> {
        let bits = self.config.net_unit == crate::config::NetUnit::Bits;
        Box::new(move |v| crate::sensors::fmt_rate_u(v as f64, bits))
    }

    // ---------------------------------------------------------- overview --

    fn overview_tab(&self) -> Element<'_, Message> {
        let s = &self.snap;
        fn tile<'a>(title_s: &'static str, value: String, sub: String, vis: Element<'a, Message>, tab: Tab) -> Element<'a, Message> {
            card_button(
                column![
                    row![
                        widget::text(title_s).size(12).font(cosmic::font::semibold()).class(cosmic::theme::Text::Custom(dim)),
                        hspace(),
                        widget::text(value).size(15).font(cosmic::font::bold()),
                    ]
                    .align_y(Alignment::Center),
                    vis,
                    widget::text(sub)
                        .size(10.5)
                        .wrapping(Wrapping::None)
                        .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)))
                        .class(cosmic::theme::Text::Custom(dim)),
                ]
                .spacing(6),
                Message::SelectTab(tab),
            )
        }
        let mini = |series: Vec<(&History, Color, &'static str)>, mirror: bool, max: Option<f32>, fmt: Box<dyn Fn(f32) -> String>| {
            self.graph(series, false, mirror, max, true, 50.0, fmt)
        };

        let cpu = tile(
            "CPU",
            pct(s.cpu.total),
            format!(
                "{} · {:.1} GHz",
                s.cpu.temp.map(|t| self.temp_full(t)).unwrap_or_else(|| "—".into()),
                s.cpu.freq_mhz / 1000.0
            ),
            mini(vec![(&self.hist.cpu_total, self.color(Role::CpuUser), "CPU")], false, Some(1.0), Box::new(pct)),
            Tab::Cpu,
        );
        let gpu = self.gpu().map(|g| {
            let second = if g.vram_total > 0 {
                format!("{} VRAM", fmt_bytes(g.vram_used))
            } else {
                g.clock_mhz.map(|c| format!("{c} MHz")).unwrap_or_default()
            };
            tile(
                "GPU",
                g.util.map(pct).unwrap_or_else(|| "—".into()),
                format!("{} · {}", g.temp.map(|t| self.temp_full(t)).unwrap_or_else(|| "—".into()), second),
                mini(vec![(&self.hist.gpu, self.color(Role::Gpu), "GPU")], false, Some(1.0), Box::new(pct)),
                Tab::Gpu,
            )
        });
        let mem = tile(
            "Memory",
            pct(s.mem.pressure()),
            format!("{} of {} used", fmt_bytes(s.mem.total.saturating_sub(s.mem.available)), fmt_bytes(s.mem.total)),
            mini(vec![(&self.hist.mem, self.color(Role::MemApp), "Pressure")], false, Some(1.0), Box::new(pct)),
            Tab::Memory,
        );
        let net = tile(
            "Network",
            format!("↓ {}", self.rate_short(s.net.rx_bps)),
            format!("↑ {}  ·  {}", self.rate(s.net.tx_bps), s.net.iface),
            mini(
                vec![(&self.hist.rx, self.color(Role::NetDown), "↓"), (&self.hist.tx, self.color(Role::NetUp), "↑")],
                true,
                None,
                self.rate_fmt(),
            ),
            Tab::Network,
        );
        let root = s.disk.volumes.iter().find(|v| v.mount == "/");
        let disk = tile(
            "Disks",
            format!("R {}", self.rate_short(s.disk.read_bps)),
            format!(
                "W {}  ·  {} free",
                self.rate(s.disk.write_bps),
                root.map(|r| fmt_bytes(r.available)).unwrap_or_default()
            ),
            mini(
                vec![(&self.hist.rd, self.color(Role::DiskRead), "Read"), (&self.hist.wr, self.color(Role::DiskWrite), "Write")],
                true,
                None,
                self.rate_fmt(),
            ),
            Tab::Disks,
        );
        let hottest = s.temps.iter().max_by(|a, b| a.value.total_cmp(&b.value));
        let mut temps_col = widget::column::with_capacity(3).spacing(2);
        let mut ts: Vec<&TempReading> = s.temps.iter().collect();
        ts.sort_by(|a, b| b.value.total_cmp(&a.value));
        for t in ts.iter().take(3) {
            temps_col = temps_col.push(
                row![
                    widget::text(t.label.clone())
                        .size(11)
                        .wrapping(Wrapping::None)
                        .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)))
                        .width(Length::Fill),
                    widget::text(self.temp(t.value)).size(11).font(cosmic::font::semibold()).class(cosmic::theme::Text::Color(temp_color(t.value))),
                ]
                .spacing(6),
            );
        }
        let sensors = tile(
            "Sensors",
            hottest.map(|t| self.temp(t.value)).unwrap_or_else(|| "—".into()),
            format!("{} sensors", s.temps.len()),
            container(temps_col).height(Length::Fixed(50.0)).center_y(Length::Fixed(50.0)).into(),
            Tab::Sensors,
        );

        let battery = s.power.main().map(|b| {
            tile(
                "Battery",
                pct(b.level),
                battery_status(&b, s.power.ac_online),
                mini(vec![(&self.hist.bat_level, battery_color(b.level), "Charge")], false, Some(1.0), Box::new(pct)),
                Tab::Battery,
            )
        });
        let mut tiles: Vec<Element<'_, Message>> = vec![cpu];
        if let Some(g) = gpu {
            tiles.push(g);
        }
        tiles.extend([mem, net, disk, sensors]);
        if let Some(b) = battery {
            tiles.push(b);
        }
        let mut grid = widget::column::with_capacity(3).spacing(10);
        let mut it = tiles.into_iter();
        loop {
            match (it.next(), it.next()) {
                (Some(a), Some(b)) => grid = grid.push(row![a, b].spacing(10)),
                (Some(a), None) => {
                    grid = grid.push(row![a, widget::Space::new().width(Length::Fill)].spacing(10));
                    break;
                }
                _ => break,
            }
        }
        column![row![title("Overview"), hspace(), self.range_picker()].align_y(Alignment::Center), grid]
            .spacing(10)
            .into()
    }

    // --------------------------------------------------------------- CPU --

    fn cpu_tab(&self) -> Element<'_, Message> {
        let c = &self.snap.cpu;
        let (cu, cs) = (self.color(Role::CpuUser), self.color(Role::CpuSystem));
        let idle = (1.0 - c.total).max(0.0);

        let hero = card(
            column![
                header("Processor", c.model.clone(), big_value(pct(c.total))),
                self.graph(
                    vec![(&self.hist.cpu_sys, cs, "System"), (&self.hist.cpu_user, cu, "User")],
                    true,
                    false,
                    Some(1.0),
                    false,
                    110.0,
                    Box::new(pct_precise),
                ),
                row![
                    legend(cu, "User", pct(c.user)),
                    legend(cs, "System", pct(c.system)),
                    legend(with_alpha(NEUTRAL, 0.5), "Idle", pct(idle)),
                    hspace(),
                    self.range_picker(),
                ]
                .spacing(14)
                .align_y(Alignment::Center),
            ]
            .spacing(12),
        );

        let threads = c.cores.len();
        let cores = card(
            column![
                row![
                    title("Cores"),
                    hspace(),
                    caption(format!(
                        "{} cores · {} threads",
                        if c.physical_cores > 0 { c.physical_cores } else { threads },
                        threads
                    )),
                ]
                .align_y(Alignment::Center),
                canvas(CoreMeters { values: self.cores(), color: cu, gap: 4.0, track: true, heat: true })
                    .width(Length::Fill)
                    .height(Length::Fixed(54.0)),
            ]
            .spacing(10),
        );

        let stats = card(stat_grid(vec![
            ("Frequency", format!("{:.2} GHz", c.freq_mhz / 1000.0)),
            ("Max boost", if c.max_freq_mhz > 0.0 { format!("{:.2} GHz", c.max_freq_mhz / 1000.0) } else { "—".into() }),
            ("Temperature", c.temp.map(|t| self.temp_full(t)).unwrap_or_else(|| "—".into())),
            ("Load 1m", format!("{:.2}", c.load.0)),
            ("Load 5m", format!("{:.2}", c.load.1)),
            ("Load 15m", format!("{:.2}", c.load.2)),
        ]));

        let mut col = column![hero, cores, stats].spacing(10);
        if self.config.show_processes {
            let mut procs = self.snap.procs.clone();
            procs.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));
            col = col.push(card(ranked_list(
                "Top Processes",
                procs.iter().take(self.config.process_count).map(|p| (p.name.clone(), p.cpu.min(1.0), pct_precise(p.cpu))).collect(),
                cu,
            )));
        }
        col.into()
    }

    // --------------------------------------------------------------- GPU --

    fn gpu_tab(&self) -> Element<'_, Message> {
        let Some(g) = self.gpu() else {
            return card(caption("No GPU detected.")).into();
        };
        let (cg, cm) = (self.color(Role::Gpu), self.color(Role::GpuMemory));
        let vram = g.vram_frac();
        let opt = |v: Option<f32>| v.map(pct).unwrap_or_else(|| "—".into());
        let mhz = |v: Option<u32>| v.map(|c| format!("{c} MHz")).unwrap_or_else(|| "—".into());

        let mut col = widget::column::with_capacity(6).spacing(10);

        // Several GPUs (e.g. laptop iGPU + dGPU): let the user pick one.
        if self.snap.gpus.len() > 1 {
            col = col.push(chips(
                self.snap
                    .gpus
                    .iter()
                    .map(|x| chip(x.name.clone(), x.id == g.id, Message::SelectGpu(x.id.clone())))
                    .collect(),
            ));
        }

        let subtitle = match (g.integrated, g.vendor) {
            (true, _) => format!("{} · integrated", g.name),
            _ => g.name.clone(),
        };
        let big = match g.util {
            Some(u) => pct(u),
            None => g.clock_mhz.map(|c| format!("{c} MHz")).unwrap_or_else(|| "—".into()),
        };
        let mut series = vec![(&self.hist.gpu, cg, "GPU")];
        if vram.is_some() {
            series.push((&self.hist.gpu_vram, cm, "VRAM"));
        }
        let mut legend_row = widget::row::with_capacity(4).spacing(14).align_y(Alignment::Center);
        legend_row = legend_row.push(legend(cg, "Utilization", opt(g.util)));
        if let Some(v) = vram {
            legend_row = legend_row.push(legend(cm, "VRAM", pct(v)));
        }
        if let Some(b) = g.mem_util {
            legend_row = legend_row.push(legend(NEUTRAL, "Bus", pct(b)));
        }
        legend_row = legend_row.push(hspace()).push(self.range_picker());
        let mut hero = widget::column::with_capacity(3).spacing(12).push(header("Graphics", subtitle, big_value(big)));
        if g.util.is_some() {
            hero = hero.push(self.graph(series, false, false, Some(1.0), false, 110.0, Box::new(pct)));
        } else {
            hero = hero.push(caption("This driver doesn't report GPU utilization; showing clocks and sensors instead."));
        }
        col = col.push(card(hero.push(legend_row)));

        // Gauges only for what the hardware reports.
        let temp = g.temp.unwrap_or(0.0);
        let power_frac = match (g.power_w, g.power_limit_w) {
            (Some(p), Some(l)) if l > 0.0 => p / l,
            _ => 0.0,
        };
        let mut gauges = widget::row::with_capacity(3).spacing(8);
        let mut n_gauges = 0;
        if let Some(v) = vram {
            gauges = gauges.push(gauge(
                vec![(self.a("vram", v), cm)],
                pct(v),
                "VRAM",
                format!("{} / {}", fmt_bytes(g.vram_used), fmt_bytes(g.vram_total)),
            ));
            n_gauges += 1;
        }
        if let Some(p) = g.power_w {
            gauges = gauges.push(gauge(
                vec![(self.a("gpu_power", power_frac), rgb(0xFB, 0xBF, 0x24))],
                format!("{p:.0} W"),
                "Power",
                g.power_limit_w.map(|l| format!("limit {l:.0} W")).unwrap_or_default(),
            ));
            n_gauges += 1;
        }
        if let Some(t) = g.temp {
            gauges = gauges.push(gauge(
                vec![(self.a("gpu_temp", temp) / 100.0, temp_color(temp))],
                self.temp(t),
                "Temperature",
                match (g.fan_pct, g.fan_rpm) {
                    (Some(f), _) => format!("fan {f}%"),
                    (None, Some(r)) => format!("fan {r} RPM"),
                    _ => String::new(),
                },
            ));
            n_gauges += 1;
        }
        if n_gauges > 0 {
            col = col.push(card(gauges));
        }

        let mut stats = vec![("Core clock", mhz(g.clock_mhz)), ("Max clock", mhz(g.max_clock_mhz))];
        if g.mem_clock_mhz.is_some() {
            stats.push(("Memory clock", mhz(g.mem_clock_mhz)));
        }
        if g.fan_pct.is_some() || g.fan_rpm.is_some() {
            stats.push((
                "Fan",
                g.fan_pct.map(|f| format!("{f}%")).or(g.fan_rpm.map(|r| format!("{r} RPM"))).unwrap_or_default(),
            ));
        }
        if let Some(e) = g.encoder {
            stats.push(("Encoder", pct(e)));
        }
        if vram.is_some() {
            stats.push(("VRAM free", fmt_bytes(g.vram_total.saturating_sub(g.vram_used))));
        }
        col = col.push(card(stat_grid(stats)));

        if self.config.show_processes && !self.snap.gpu_procs.is_empty() && g.vram_total > 0 {
            col = col.push(card(ranked_list(
                "GPU Memory by App",
                self.snap
                    .gpu_procs
                    .iter()
                    .take(self.config.process_count)
                    .map(|(n, b)| (n.clone(), *b as f32 / g.vram_total.max(1) as f32, fmt_bytes(*b)))
                    .collect(),
                cm,
            )));
        }
        col.into()
    }

    // ------------------------------------------------------------ Memory --

    fn mem_tab(&self) -> Element<'_, Message> {
        let m = &self.snap.mem;
        let t = m.total.max(1) as f32;
        let (ca, cc) = (self.color(Role::MemApp), self.color(Role::MemCache));
        const S: f32 = 120.0;
        let ring = stack![
            canvas(Ring {
                segments: vec![(self.a("mem_app", m.app as f32 / t), ca), (self.a("mem_cache", m.cache as f32 / t), cc)],
                thickness: 12.0
            })
            .width(Length::Fixed(S))
            .height(Length::Fixed(S)),
            container(
                column![widget::text(pct(m.pressure())).size(24).font(cosmic::font::semibold()), caption("pressure")]
                    .align_x(Alignment::Center)
            )
            .center(Length::Fixed(S)),
        ];
        let legend_col = column![
            legend_row(Some(ca), "App memory", fmt_bytes(m.app)),
            legend_row(Some(cc), "Cached", fmt_bytes(m.cache)),
            legend_row(Some(with_alpha(NEUTRAL, 0.5)), "Free", fmt_bytes(m.free)),
            widget::divider::horizontal::light(),
            legend_row(None, "Total", fmt_bytes(m.total)),
            legend_row(None, "Available", fmt_bytes(m.available)),
        ]
        .spacing(7)
        .width(Length::Fill);

        let hero = card(
            column![
                header("Memory", format!("{} installed", fmt_bytes(m.total)), big_value(pct(m.pressure()))),
                row![ring, legend_col].spacing(18).align_y(Alignment::Center),
                self.graph(vec![(&self.hist.mem, ca, "Pressure")], false, false, Some(1.0), false, 64.0, Box::new(pct)),
                row![caption("Memory pressure"), hspace(), self.range_picker()].align_y(Alignment::Center),
            ]
            .spacing(12),
        );

        let swap_frac = if m.swap_total > 0 { m.swap_used as f32 / m.swap_total as f32 } else { 0.0 };
        let swap = card(
            column![
                row![title("Swap"), hspace(), caption(format!("{} of {}", fmt_bytes(m.swap_used), fmt_bytes(m.swap_total)))]
                    .align_y(Alignment::Center),
                bar(vec![(self.a("swap", swap_frac), self.color(Role::GpuMemory))], 8.0),
            ]
            .spacing(10),
        );

        let mut col = column![hero, swap].spacing(10);
        if self.config.show_processes {
            let mut procs = self.snap.procs.clone();
            procs.sort_by(|a, b| b.mem.cmp(&a.mem));
            col = col.push(card(ranked_list(
                "Top Processes",
                procs.iter().take(self.config.process_count).map(|p| (p.name.clone(), p.mem as f32 / t, fmt_bytes(p.mem))).collect(),
                ca,
            )));
        }
        col.into()
    }

    // ----------------------------------------------------------- Network --

    fn net_tab(&self) -> Element<'_, Message> {
        let n = &self.snap.net;
        let (cd, cu) = (self.color(Role::NetDown), self.color(Role::NetUp));
        let rate = |label: &'static str, arrow: &'static str, v: f64, col: Color, peak: f32| -> Element<'_, Message> {
            column![
                row![widget::text(arrow).size(13).font(cosmic::font::bold()).class(cosmic::theme::Text::Color(col)), caption(label)]
                    .spacing(6)
                    .align_y(Alignment::Center),
                widget::text(self.rate(v)).size(22).font(cosmic::font::semibold()),
                caption(format!("peak {}", self.rate(peak as f64))),
            ]
            .spacing(2)
            .width(Length::Fill)
            .into()
        };
        let sub = match n.link_mbps {
            Some(s) if s >= 1000 => format!("{} · {} Gbps link", n.iface, s / 1000),
            Some(s) => format!("{} · {} Mbps link", n.iface, s),
            None => n.iface.clone(),
        };
        let span = (self.config.range.secs() * 1000 / self.config.interval_ms) as usize;
        let hero = card(
            column![
                header("Network", sub, self.range_picker()),
                row![
                    rate("Download", "↓", n.rx_bps, cd, self.hist.rx.last_n(span).iter().copied().fold(0.0, f32::max)),
                    rate("Upload", "↑", n.tx_bps, cu, self.hist.tx.last_n(span).iter().copied().fold(0.0, f32::max)),
                ],
                self.graph(vec![(&self.hist.rx, cd, "↓"), (&self.hist.tx, cu, "↑")], false, true, None, true, 120.0, self.rate_fmt()),
            ]
            .spacing(12),
        );
        let details = card(stat_list(vec![
            ("IPv4", n.ipv4.clone().unwrap_or_else(|| "—".into())),
            ("IPv6", n.ipv6.clone().unwrap_or_else(|| "—".into())),
            ("MAC", n.mac.clone().unwrap_or_else(|| "—".into())),
            ("Received since boot", fmt_bytes(n.rx_total)),
            ("Sent since boot", fmt_bytes(n.tx_total)),
        ]));
        column![hero, details].spacing(10).into()
    }

    // ------------------------------------------------------------- Disks --

    fn disk_tab(&self) -> Element<'_, Message> {
        let d = &self.snap.disk;
        let (cr, cw) = (self.color(Role::DiskRead), self.color(Role::DiskWrite));
        let big = |label: &'static str, c: Color, v: f64| -> Element<'_, Message> {
            column![
                row![dot(c), caption(label)].spacing(6).align_y(Alignment::Center),
                widget::text(self.rate(v)).size(22).font(cosmic::font::semibold()),
            ]
            .spacing(2)
            .width(Length::Fill)
            .into()
        };
        let io = card(
            column![
                header("Disk Activity", "All physical disks".into(), self.range_picker()),
                row![big("Read", cr, d.read_bps), big("Write", cw, d.write_bps)],
                self.graph(vec![(&self.hist.rd, cr, "Read"), (&self.hist.wr, cw, "Write")], false, true, None, true, 100.0, self.rate_fmt()),
            ]
            .spacing(12),
        );

        let mut vols = widget::column::with_capacity(d.volumes.len() + 1).spacing(16).push(title("Volumes"));
        for v in &d.volumes {
            let used = v.total.saturating_sub(v.available);
            let frac = used as f32 / v.total.max(1) as f32;
            vols = vols.push(
                column![
                    row![
                        column![widget::text(v.name.clone()).size(13).font(cosmic::font::semibold()), caption(format!("{} · {}{}", v.mount, v.fs, if v.removable { " · removable" } else { "" }))],
                        hspace(),
                        column![
                            widget::text(format!("{} free", fmt_bytes(v.available))).size(13).font(cosmic::font::semibold()),
                            caption(format!("{} of {}", fmt_bytes(used), fmt_bytes(v.total))),
                        ]
                        .align_x(Alignment::End),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                    bar(vec![(frac, load_color(frac))], 6.0),
                ]
                .spacing(8),
            );
        }

        let mut col = column![io, card(vols)].spacing(10);
        if self.config.show_processes {
            let mut procs = self.snap.procs.clone();
            procs.sort_by(|a, b| (b.read_bps + b.write_bps).total_cmp(&(a.read_bps + a.write_bps)));
            col = col.push(card(ranked_list(
                "Disk Activity by App",
                procs
                    .iter()
                    .filter(|p| p.read_bps + p.write_bps > 0.0)
                    .take(self.config.process_count)
                    .map(|p| (p.name.clone(), (p.read_bps + p.write_bps) as f32, self.rate(p.read_bps + p.write_bps)))
                    .collect(),
                cr,
            )));
        }
        col.into()
    }

    // ----------------------------------------------------------- Sensors --

    fn battery_tab(&self) -> Element<'_, Message> {
        let Some(b) = self.snap.power.main() else {
            return card(caption("No battery on this machine.")).into();
        };
        let color = battery_color(b.level);
        const S: f32 = 120.0;
        let ring = stack![
            canvas(Ring { segments: vec![(self.a("battery", b.level), color)], thickness: 12.0 })
                .width(Length::Fixed(S))
                .height(Length::Fixed(S)),
            container(
                column![
                    widget::text(pct(b.level)).size(24).font(cosmic::font::semibold()),
                    caption(match b.status {
                        Status::Charging => "charging",
                        Status::Full => "full",
                        Status::NotCharging => "on hold",
                        Status::Discharging => "on battery",
                        Status::Unknown => "",
                    }),
                ]
                .align_x(Alignment::Center)
            )
            .center(Length::Fixed(S)),
        ];
        let source = match self.snap.power.ac_online {
            Some(true) => "Power adapter",
            Some(false) => "Battery",
            None => "—",
        };
        let details = column![
            legend_row(None, "Status", battery_status(&b, self.snap.power.ac_online)),
            legend_row(None, "Power draw", b.power_w.map(|p| format!("{p:.1} W")).unwrap_or_else(|| "—".into())),
            legend_row(None, "Power source", source.into()),
            legend_row(None, "Energy", match (b.energy_now_wh, b.energy_full_wh) {
                (Some(n), Some(f)) => format!("{n:.1} / {f:.1} Wh"),
                _ => "—".into(),
            }),
        ]
        .spacing(9)
        .width(Length::Fill);

        let hero = card(
            column![
                header("Battery", b.name.clone(), big_value(pct(b.level))),
                row![ring, details].spacing(18).align_y(Alignment::Center),
            ]
            .spacing(12),
        );

        let power_graph = card(
            column![
                row![title("Power draw"), hspace(), self.range_picker()].align_y(Alignment::Center),
                self.graph(
                    vec![(&self.hist.bat_power, rgb(0xFB, 0xBF, 0x24), "Power")],
                    false,
                    false,
                    None,
                    false,
                    90.0,
                    Box::new(|w| format!("{w:.1} W")),
                ),
                self.graph(vec![(&self.hist.bat_level, color, "Charge")], false, false, Some(1.0), false, 60.0, Box::new(pct)),
                caption("Charge level"),
            ]
            .spacing(10),
        );

        let mut stats = Vec::new();
        if let Some(h) = b.health() {
            stats.push(("Health", pct(h)));
        }
        if let Some(c) = b.cycles {
            stats.push(("Cycles", c.to_string()));
        }
        if let Some(d) = b.energy_design_wh {
            stats.push(("Design capacity", format!("{d:.1} Wh")));
        }
        if let Some(f) = b.energy_full_wh {
            stats.push(("Full charge", format!("{f:.1} Wh")));
        }
        if let Some(t) = b.technology.clone() {
            stats.push(("Chemistry", t));
        }
        let mut col = column![hero, power_graph].spacing(10);
        if !stats.is_empty() {
            col = col.push(card(stat_grid(stats)));
        }
        col.into()
    }

    fn sensors_tab(&self) -> Element<'_, Message> {
        let mut groups: Vec<(String, Vec<&TempReading>)> = Vec::new();
        for t in &self.snap.temps {
            match groups.iter_mut().find(|(g, _)| *g == t.group) {
                Some((_, v)) => v.push(t),
                None => groups.push((t.group.clone(), vec![t])),
            }
        }
        let order = ["CPU", "GPU", "Storage", "Motherboard", "System", "Network", "Other"];
        groups.sort_by_key(|(g, _)| order.iter().position(|o| o == g).unwrap_or(99));

        let row_of = |label: String, frac: f32, color: Color, value: String| -> Element<'_, Message> {
            row![
                widget::text(label)
                    .size(13)
                    .wrapping(Wrapping::None)
                    .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)))
                    .width(Length::FillPortion(5)),
                container(bar(vec![(frac, color)], 6.0)).width(Length::FillPortion(4)),
                container(widget::text(value).size(13).font(cosmic::font::semibold())).width(Length::Fixed(64.0)).align_x(Alignment::End),
            ]
            .spacing(12)
            .align_y(Alignment::Center)
            .into()
        };

        let mut col = widget::column::with_capacity(groups.len() + 2).spacing(10);
        for (g, items) in groups {
            let mut c = widget::column::with_capacity(items.len() + 1).spacing(12).push(title(g));
            for t in items {
                let scale = t.crit.or(t.high).unwrap_or(100.0).max(t.value);
                c = c.push(row_of(t.label.clone(), t.value / scale, temp_color(t.value), self.temp_full(t.value)));
            }
            col = col.push(card(c));
        }

        if !self.snap.fans.is_empty() {
            let mut c = widget::column::with_capacity(self.snap.fans.len() + 1).spacing(12).push(title("Fans"));
            for f in &self.snap.fans {
                let v = match (f.rpm, f.pct) {
                    (Some(r), _) => format!("{r} RPM"),
                    (None, Some(p)) => format!("{p}%"),
                    _ => "—".into(),
                };
                let frac = f.pct.map(|p| p as f32 / 100.0).or(f.rpm.map(|r| r as f32 / 3000.0)).unwrap_or(0.0);
                c = c.push(row_of(f.label.clone(), frac, rgb(0x60, 0xA5, 0xFA), v));
            }
            col = col.push(card(c));
        }

        if !self.snap.batteries.is_empty() {
            let mut c = widget::column::with_capacity(self.snap.batteries.len() + 1).spacing(12).push(title("Devices"));
            for b in &self.snap.batteries {
                let (frac, value) = match (b.pct, b.level.as_deref()) {
                    (Some(p), _) => (p as f32 / 100.0, format!("{p}%")),
                    (None, Some(l)) => (
                        match l {
                            "Full" => 1.0,
                            "High" => 0.8,
                            "Normal" => 0.55,
                            "Low" => 0.2,
                            "Critical" => 0.07,
                            _ => 0.0,
                        },
                        l.to_string(),
                    ),
                    _ => (0.0, "—".into()),
                };
                let color = if frac < 0.25 { rgb(0xF8, 0x71, 0x71) } else { rgb(0x34, 0xD3, 0x99) };
                let label = if b.status == "Charging" { format!("{} ⚡", b.name) } else { b.name.clone() };
                c = c.push(row_of(label, frac, color, value));
            }
            col = col.push(card(c));
        }
        col.into()
    }
}

fn gauge<'a>(segments: Vec<(f32, Color)>, center: String, label: &'static str, sub: String) -> Element<'a, Message> {
    const S: f32 = 84.0;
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

fn battery_color(level: f32) -> Color {
    if level < 0.1 {
        rgb(0xF8, 0x71, 0x71)
    } else if level < 0.2 {
        rgb(0xFB, 0x92, 0x3C)
    } else {
        rgb(0x34, 0xD3, 0x99)
    }
}

/// "2h 15m remaining", "Charging · 45m to full", "Fully charged"…
fn battery_status(b: &SystemBattery, ac: Option<bool>) -> String {
    match (b.status, b.time_left_s) {
        (Status::Discharging, Some(t)) => format!("{} remaining", fmt_duration(t)),
        (Status::Discharging, None) => "On battery".into(),
        (Status::Charging, Some(t)) => format!("{} until full", fmt_duration(t)),
        (Status::Charging, None) => "Charging".into(),
        (Status::Full, _) => "Fully charged".into(),
        (Status::NotCharging, _) => "Plugged in, not charging".into(),
        (Status::Unknown, _) if ac == Some(true) => "Plugged in".into(),
        _ => "—".into(),
    }
}
