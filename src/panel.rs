//! The panel (menu bar) items.

use cosmic::iced::widget::text::LineHeight;
use cosmic::iced::widget::{column, row};
use cosmic::iced::{Alignment, Color, Length, Rectangle};
use cosmic::widget::{self, button, canvas, container};
use cosmic::{Element, Theme};

use crate::app::{App, Message, Tab};
use crate::charts::{CoreMeters, Level, Ring, Spark, on_color, with_alpha};
use crate::config::{Kind, Mode, Role, TextSize};
use crate::palette::temp_color;
use crate::ui::dim;

const BARS: usize = 14;

struct Metrics {
    horizontal: bool,
    stacked: bool,
    height: f32,
    vis_h: f32,
    pad: u16,
    label: f32,
    value: f32,
    line: f32,
    /// False for the settings preview: same look, no buttons.
    interactive: bool,
}

pub fn anchor_rect(offset: cosmic::iced::Vector, bounds: Rectangle) -> Rectangle<i32> {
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

/// Short tag for a sensor shown in the panel, based on what kind of sensor it is.
fn sensor_tag(t: &crate::sensors::TempReading) -> String {
    match t.group.as_str() {
        "CPU" => "CPU".into(),
        "GPU" => "GPU".into(),
        "Storage" if t.label.contains("Hard Drive") => "HDD".into(),
        "Storage" => "SSD".into(),
        "Motherboard" => "MB".into(),
        "Network" => "WIFI".into(),
        _ => t.label.split_whitespace().next().unwrap_or("").chars().take(4).collect::<String>().to_uppercase(),
    }
}

impl App {
    fn metrics(&self) -> Metrics {
        let horizontal = self.core.applet.is_horizontal();
        let (_, icon) = self.core.applet.suggested_size(true);
        let (pad_major, pad_minor) = self.core.applet.suggested_padding(true);
        let height = (icon + 2 * pad_minor) as f32;
        let (label, value, line) = match self.config.text_size {
            TextSize::Small => (8.0, 11.0, 9.5),
            TextSize::Medium => (8.5, 12.5, 10.5),
            TextSize::Large => (9.5, 14.0, 11.5),
        };
        Metrics {
            horizontal,
            stacked: horizontal && height >= 30.0 && self.config.show_labels,
            height,
            vis_h: (height - 2.0 * pad_minor as f32 - 2.0).clamp(10.0, 22.0),
            pad: pad_major,
            label,
            value,
            line,
            interactive: true,
        }
    }

    pub fn panel_view(&self) -> Element<'_, Message> {
        let content = self.panel_content();
        self.core.applet.autosize_window(content).into()
    }

    pub fn panel_content(&self) -> Element<'_, Message> {
        self.panel_items(self.metrics())
    }

    /// A non-interactive copy of the panel items for the settings preview.
    pub fn panel_preview(&self) -> Element<'_, Message> {
        let mut m = self.metrics();
        m.interactive = false;
        // The popup may be opened from a vertical panel; preview horizontally.
        m.horizontal = true;
        m.stacked = m.height >= 30.0 && self.config.show_labels;
        self.panel_items(m)
    }

    fn panel_items(&self, m: Metrics) -> Element<'_, Message> {
        let mut items: Vec<Element<'_, Message>> = Vec::new();
        for it in self.config.items.iter().filter(|i| i.enabled) {
            if let Some(e) = self.item(it.kind, it.mode, &m) {
                items.push(e);
            }
        }

        if items.is_empty() {
            return self
                .core
                .applet
                .icon_button("utilities-system-monitor-symbolic")
                .on_press_with_rectangle(|o, b| Message::Open(Tab::Overview, anchor_rect(o, b)))
                .into();
        }

        if self.config.combined {
            let inner: Element<'_, Message> = if m.horizontal {
                widget::row::with_children(items).spacing(10).align_y(Alignment::Center).into()
            } else {
                widget::column::with_children(items).spacing(6).align_x(Alignment::Center).into()
            };
            self.segment_button(Tab::Overview, inner, &m)
        } else if m.horizontal {
            widget::row::with_children(items).spacing(2).align_y(Alignment::Center).into()
        } else {
            widget::column::with_children(items).spacing(2).align_x(Alignment::Center).into()
        }
    }

    fn item(&self, kind: Kind, mode: Mode, m: &Metrics) -> Option<Element<'_, Message>> {
        let s = &self.snap;
        let graph_mode = matches!(mode, Mode::Graph | Mode::GraphOnly) && m.horizontal;
        let show_text = mode != Mode::GraphOnly || !m.horizontal;
        let phase = self.panel_phase();
        let spark = |vals: Vec<f32>, second: Option<Vec<f32>>, c1: Color, c2: Color, max: Option<f32>| -> Element<'_, Message> {
            canvas(Spark { values: vals, second, color: c1, second_color: c2, bars: BARS, max, phase })
                .width(Length::Fixed(30.0))
                .height(Length::Fixed(m.vis_h))
                .into()
        };
        let ring = |segments: Vec<(f32, Color)>| -> Element<'_, Message> {
            canvas(Ring { segments, thickness: (m.vis_h / 5.0).clamp(2.5, 4.0) })
                .width(Length::Fixed(m.vis_h))
                .height(Length::Fixed(m.vis_h))
                .into()
        };

        let e = match kind {
            Kind::Cpu => {
                let c = self.pcolor(Role::CpuUser);
                let vis: Option<Element<'_, Message>> = match mode {
                    _ if !m.horizontal => None,
                    Mode::Graph | Mode::GraphOnly => Some(spark(self.spark(&self.hist.cpu_total, BARS), None, c, c, Some(1.0))),
                    Mode::Cores => {
                        let n = s.cpu.cores.len().max(1) as f32;
                        Some(
                            canvas(CoreMeters { values: self.panel_cores(), color: c, gap: 1.0, track: true, heat: !self.config.panel_mono })
                                .width(Length::Fixed((n * 3.0).clamp(18.0, 64.0)))
                                .height(Length::Fixed(m.vis_h))
                                .into(),
                        )
                    }
                    Mode::Ring => Some(ring(vec![(self.pa("cpu", s.cpu.total), c)])),
                    _ => None,
                };
                self.segment(Tab::Cpu, vis, Kind::Cpu.short(), pct(s.cpu.total), show_text, m)
            }
            Kind::Gpu => {
                let g = self.gpu()?;
                let c = self.pcolor(Role::Gpu);
                let vis = match mode {
                    _ if !m.horizontal => None,
                    _ if graph_mode => Some(spark(self.spark(&self.hist.gpu, BARS), None, c, c, Some(1.0))),
                    Mode::Ring => Some(ring(vec![(self.pa("gpu", g.util_or_zero()), c)])),
                    _ => None,
                };
                // Without a utilization counter (some Intel drivers) show the clock.
                let value = match g.util {
                    Some(u) => pct(u),
                    None => g.clock_mhz.map(|c| format!("{:.1}G", c as f32 / 1000.0)).unwrap_or_else(|| "—".into()),
                };
                self.segment(Tab::Gpu, vis, Kind::Gpu.short(), value, show_text, m)
            }
            Kind::Memory => {
                let p = s.mem.pressure();
                let t = s.mem.total.max(1) as f32;
                let (ca, cc) = (self.pcolor(Role::MemApp), self.pcolor(Role::MemCache));
                let vis = match mode {
                    _ if !m.horizontal => None,
                    Mode::Bar => Some(
                        canvas(Level { value: self.pa("mem", p), color: ca })
                            .width(Length::Fixed(6.0))
                            .height(Length::Fixed(m.vis_h))
                            .into(),
                    ),
                    Mode::Ring => Some(ring(vec![
                        (self.pa("mem_app", s.mem.app as f32 / t), ca),
                        (self.pa("mem_cache", s.mem.cache as f32 / t), with_alpha(cc, if self.config.panel_mono { 0.4 } else { 0.8 })),
                    ])),
                    Mode::Graph => Some(spark(self.spark(&self.hist.mem, BARS), None, ca, ca, Some(1.0))),
                    _ => None,
                };
                self.segment(Tab::Memory, vis, Kind::Memory.short(), pct(p), show_text, m)
            }
            Kind::Network => {
                let (cd, cu) = (self.pcolor(Role::NetDown), self.pcolor(Role::NetUp));
                let vis = if graph_mode {
                    Some(spark(self.spark(&self.hist.tx, BARS), Some(self.spark(&self.hist.rx, BARS)), cu, cd, None))
                } else {
                    None
                };
                self.dual(
                    Tab::Network,
                    vis,
                    show_text.then(|| (("↑".into(), self.rate_short(s.net.tx_bps), cu), ("↓".into(), self.rate_short(s.net.rx_bps), cd))),
                    m,
                )
            }
            Kind::Disk => {
                let (cr, cw) = (self.pcolor(Role::DiskRead), self.pcolor(Role::DiskWrite));
                if mode == Mode::Space {
                    let root = s.disk.volumes.iter().find(|v| v.mount == "/")?;
                    let used = 1.0 - root.available as f32 / root.total.max(1) as f32;
                    let vis = m.horizontal.then(|| ring(vec![(used, self.pstatus(crate::palette::load_color(used)))]));
                    self.segment(Tab::Disks, vis, "DISK", pct(used), true, m)
                } else {
                    let vis = if graph_mode && m.horizontal {
                        Some(spark(self.spark(&self.hist.rd, BARS), Some(self.spark(&self.hist.wr, BARS)), cr, cw, None))
                    } else {
                        None
                    };
                    self.dual(
                        Tab::Disks,
                        vis,
                        Some((("R".into(), self.rate_short(s.disk.read_bps), cr), ("W".into(), self.rate_short(s.disk.write_bps), cw))),
                        m,
                    )
                }
            }
            Kind::Battery => {
                let b = s.power.main()?;
                let charging = b.status == crate::power::Status::Charging;
                let c = self.pstatus(if b.level < 0.1 {
                    crate::palette::rgb(0xF8, 0x71, 0x71)
                } else if b.level < 0.2 {
                    crate::palette::rgb(0xFB, 0x92, 0x3C)
                } else {
                    crate::palette::rgb(0x34, 0xD3, 0x99)
                });
                let vis = match mode {
                    _ if !m.horizontal => None,
                    Mode::Bar => Some(
                        canvas(Level { value: self.pa("battery", b.level), color: c })
                            .width(Length::Fixed(7.0))
                            .height(Length::Fixed(m.vis_h))
                            .into(),
                    ),
                    Mode::Ring => Some(ring(vec![(self.pa("battery", b.level), c)])),
                    _ => None,
                };
                let value = format!("{}{}", pct(b.level), if charging { "⚡" } else { "" });
                self.segment(Tab::Battery, vis, Kind::Battery.short(), value, true, m)
            }
            Kind::Sensors => {
                let labels = self.panel_sensor_labels();
                let vals: Vec<(String, String, Color)> = labels
                    .iter()
                    .filter_map(|l| s.temps.iter().find(|t| &t.label == l))
                    .map(|t| (sensor_tag(t), self.temp(t.value), self.pstatus(temp_color(t.value))))
                    .collect();
                match vals.len() {
                    0 => return None,
                    1 => {
                        let (tag, v, _c) = vals.into_iter().next().unwrap();
                        self.segment(Tab::Sensors, None, "TEMP", format!("{tag} {v}"), true, m)
                    }
                    2 => {
                        let mut it = vals.into_iter();
                        let a = it.next().unwrap();
                        let b = it.next().unwrap();
                        self.dual(Tab::Sensors, None, Some(((a.0, a.1, a.2), (b.0, b.1, b.2))), m)
                    }
                    _ => {
                        let mut r = widget::row::with_capacity(vals.len()).spacing(8).align_y(Alignment::Center);
                        for (tag, v, c) in vals {
                            r = r.push(
                                row![
                                    widget::text(tag).size(m.label + 1.0).font(cosmic::font::bold()).class(cosmic::theme::Text::Color(c)),
                                    widget::text(v).size(m.value).font(cosmic::font::semibold()),
                                ]
                                .spacing(3)
                                .align_y(Alignment::Center),
                            );
                        }
                        self.wrap(Tab::Sensors, r.into(), m)
                    }
                }
            }
        };
        Some(e)
    }

    /// Color for a role in the panel: the panel's text color in all-white mode.
    fn pcolor(&self, r: Role) -> Color {
        if self.config.panel_mono { on_color(&cosmic::theme::active()) } else { self.color(r) }
    }

    /// Status colors (temperatures, disk fullness) are also whitened in
    /// all-white mode.
    fn pstatus(&self, c: Color) -> Color {
        if self.config.panel_mono { on_color(&cosmic::theme::active()) } else { c }
    }

    /// Animated value for panel visuals (only eased when panel animation is on).
    fn pa(&self, key: &'static str, target: f32) -> f32 {
        if self.config.animate_panel { self.a(key, target) } else { target }
    }

    fn panel_cores(&self) -> Vec<f32> {
        if self.config.animate_panel { self.cores() } else { self.snap.cpu.cores.clone() }
    }

    fn segment<'a>(
        &'a self,
        tab: Tab,
        visual: Option<Element<'a, Message>>,
        label: &'static str,
        value: String,
        show_text: bool,
        m: &Metrics,
    ) -> Element<'a, Message> {
        let value_w = (value.chars().count() as f32 * m.value * 0.62).max(m.value * 2.4);
        let text_part: Option<Element<'a, Message>> = show_text.then(|| {
            if m.stacked {
                column![
                    widget::text(label)
                        .size(m.label)
                        .font(cosmic::font::bold())
                        .line_height(LineHeight::Relative(1.0))
                        .class(cosmic::theme::Text::Custom(dim)),
                    widget::text(value).size(m.value).font(cosmic::font::semibold()).line_height(LineHeight::Relative(1.1)),
                ]
                .spacing(1)
                .width(Length::Fixed(value_w))
                .into()
            } else if m.horizontal {
                let mut r = widget::row::with_capacity(2).spacing(4).align_y(Alignment::Center);
                if self.config.show_labels {
                    r = r.push(widget::text(label).size(m.label + 1.5).font(cosmic::font::bold()).class(cosmic::theme::Text::Custom(dim)));
                }
                r.push(container(widget::text(value).size(m.value).font(cosmic::font::semibold())).width(Length::Fixed(value_w)))
                    .into()
            } else {
                column![
                    widget::text(label).size(m.label).font(cosmic::font::bold()).class(cosmic::theme::Text::Custom(dim)),
                    widget::text(value).size(m.value - 1.5).font(cosmic::font::semibold()),
                ]
                .align_x(Alignment::Center)
                .into()
            }
        });
        let mut r = widget::row::with_capacity(2).spacing(5).align_y(Alignment::Center);
        if let Some(v) = visual {
            r = r.push(v);
        }
        if let Some(t) = text_part {
            r = r.push(t);
        }
        self.wrap(tab, r.into(), m)
    }

    fn dual<'a>(
        &'a self,
        tab: Tab,
        visual: Option<Element<'a, Message>>,
        lines: Option<((String, String, Color), (String, String, Color))>,
        m: &Metrics,
    ) -> Element<'a, Message> {
        let size = if m.stacked || !m.horizontal { m.line } else { m.value - 0.5 };
        let line = |(tag, val, col): (String, String, Color)| -> Element<'a, Message> {
            let wide = tag.chars().count() > 1;
            row![
                container(
                    widget::text(tag)
                        .size(size - 2.5)
                        .font(cosmic::font::bold())
                        .line_height(LineHeight::Relative(1.0))
                        .class(cosmic::theme::Text::Color(col))
                )
                .width(Length::Fixed(if wide { size * 2.0 } else { size * 0.9 })),
                container(widget::text(val).size(size).font(cosmic::font::semibold()).line_height(LineHeight::Relative(1.0)))
                    .width(Length::Fixed(if wide { size * 2.4 } else { size * 3.3 }))
                    .align_x(Alignment::End),
            ]
            .align_y(Alignment::Center)
            .into()
        };
        let mut r = widget::row::with_capacity(2).spacing(5).align_y(Alignment::Center);
        if let Some(v) = visual {
            r = r.push(v);
        }
        if let Some((a, b)) = lines {
            let text: Element<'a, Message> = if m.stacked || !m.horizontal || m.height >= 30.0 {
                column![line(a), line(b)].spacing(2).into()
            } else {
                row![line(a), line(b)].spacing(6).align_y(Alignment::Center).into()
            };
            r = r.push(text);
        }
        self.wrap(tab, r.into(), m)
    }

    /// In combined mode items are plain content inside one big button.
    fn wrap<'a>(&'a self, tab: Tab, content: Element<'a, Message>, m: &Metrics) -> Element<'a, Message> {
        if self.config.combined {
            content
        } else {
            self.segment_button(tab, content, m)
        }
    }

    fn segment_button<'a>(&'a self, tab: Tab, content: Element<'a, Message>, m: &Metrics) -> Element<'a, Message> {
        if !m.interactive {
            return container(content)
                .padding([0, m.pad.max(6)])
                .height(Length::Fixed(m.height))
                .center_y(Length::Fixed(m.height))
                .into();
        }
        let active = self.popup.is_some() && (self.tab == tab || self.config.combined);
        let mut b = button::custom(container(content).center_y(Length::Fill))
            .padding(if m.horizontal { [0, m.pad.max(6)] } else { [m.pad, 0] })
            .class(if active { active_style() } else { cosmic::theme::Button::AppletIcon })
            .on_press_with_rectangle(move |o, b| Message::Open(tab, anchor_rect(o, b)));
        if m.horizontal {
            b = b.height(Length::Fixed(m.height));
        }
        b.into()
    }
}

fn active_style() -> cosmic::theme::Button {
    let style = |t: &Theme| {
        let cos = t.cosmic();
        let on = on_color(t);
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
