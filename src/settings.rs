//! Settings tab: panel items, appearance, alert rules and general options.

use cosmic::iced::advanced::text::{Ellipsize, EllipsizeHeightLimit, Wrapping};
use cosmic::iced::widget::space::horizontal as hspace;
use cosmic::iced::widget::{column, row};
use cosmic::iced::{Alignment, Color, Length};
use cosmic::widget::{self, button, canvas, container, spin_button, toggler};
use cosmic::Element;

use crate::app::{App, Message, Page};
use crate::charts::{PaletteStrip, with_alpha};
use crate::config::{Kind, Metric, NetUnit, Palette, Role, TempUnit, TextSize};
use crate::palette::SWATCHES;
use crate::ui::*;

/// The color dot shown next to each panel item.
fn kind_role(k: Kind) -> Option<Role> {
    match k {
        Kind::Cpu => Some(Role::CpuUser),
        Kind::Gpu => Some(Role::Gpu),
        Kind::Memory => Some(Role::MemApp),
        Kind::Network => Some(Role::NetDown),
        Kind::Disk => Some(Role::DiskRead),
        Kind::Sensors | Kind::Battery => None,
    }
}

fn kind_desc(k: Kind) -> &'static str {
    match k {
        Kind::Cpu => "Total processor load",
        Kind::Gpu => "Graphics utilization",
        Kind::Memory => "Memory pressure",
        Kind::Network => "Upload and download speed",
        Kind::Disk => "Read and write speed, or free space",
        Kind::Sensors => "Temperatures you pick",
        Kind::Battery => "Laptop battery charge",
    }
}

impl App {
    pub fn settings_tab(&self) -> Element<'_, Message> {
        let nav = segmented(
            [(Page::Panel, "Panel"), (Page::Appearance, "Appearance"), (Page::Alerts, "Alerts"), (Page::General, "General")]
                .into_iter()
                .map(|(p, l)| (l.to_string(), self.page == p, Message::Page(p)))
                .collect(),
        );
        let body = match self.page {
            Page::Panel => self.panel_page(),
            Page::Appearance => self.appearance_page(),
            Page::Alerts => self.alerts_page(),
            Page::General => self.general_page(),
        };
        column![nav, body].spacing(8).into()
    }

    // ------------------------------------------------------------- Panel --

    fn panel_page(&self) -> Element<'_, Message> {
        let c = &self.config;
        let n = c.items.len();

        // Long panels scroll sideways instead of being clipped.
        let preview = column![
            section("Preview"),
            panel_strip(
                widget::scrollable::horizontal(container(self.panel_preview()).padding([0, 0, 6, 0]))
                    .width(Length::Fill)
                    .into()
            )
        ].spacing(6);

        let mut rows: Vec<Element<'_, Message>> = Vec::with_capacity(n);
        for (i, it) in c.items.iter().enumerate() {
            let k = it.kind;
            let expanded = self.expanded == Some(k);
            let dot_color = match kind_role(k) {
                Some(r) if !c.panel_mono => self.color(r),
                _ => crate::palette::rgb(0xE5, 0xE7, 0xEB),
            };
            let name = widget::text(k.name()).size(13).font(cosmic::font::semibold());
            let name = if it.enabled { name } else { name.class(cosmic::theme::Text::Custom(dim)) };
            let unavailable = (k == Kind::Gpu && self.gpu().is_none()) || (k == Kind::Battery && self.snap.power.main().is_none());
            let subtitle = if unavailable {
                if k == Kind::Battery { "No battery on this machine — hidden".to_string() } else { "No GPU detected — hidden".to_string() }
            } else if k.modes().len() > 1 {
                format!("{} · {}", it.mode.name(), kind_desc(k))
            } else {
                kind_desc(k).to_string()
            };

            let head = row![
                column![
                    icon_btn("go-up-symbolic", (i > 0).then_some(Message::MoveItem(k, -1))),
                    icon_btn("go-down-symbolic", (i + 1 < n).then_some(Message::MoveItem(k, 1))),
                ]
                .spacing(0),
                row_button(
                    row![
                        dot(if it.enabled { dot_color } else { with_alpha(dot_color, 0.3) }),
                        column![
                            name,
                            widget::text(subtitle)
                                .size(11)
                                .wrapping(Wrapping::None)
                                .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)))
                                .class(cosmic::theme::Text::Custom(dim)),
                        ]
                        .spacing(1)
                        .width(Length::Fill),
                        widget::icon::from_name(if expanded { "go-up-symbolic" } else { "go-down-symbolic" }).size(12),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                    Message::Expand(if expanded { None } else { Some(k) }),
                ),
                toggler(it.enabled).on_toggle(move |v| Message::ItemEnabled(k, v)),
            ]
            .spacing(6)
            .align_y(Alignment::Center);

            let mut block = widget::column::with_capacity(2).spacing(10).push(head);
            if expanded {
                let mut detail = widget::column::with_capacity(4).spacing(8);
                if k.modes().len() > 1 {
                    detail = detail.push(caption("Display style"));
                    detail = detail.push(segmented_tight(
                        k.modes().iter().map(|m| (m.name().to_string(), it.mode == *m, Message::ItemMode(k, *m))).collect(),
                    ));
                }
                if k == Kind::Sensors {
                    let chosen = self.panel_sensor_labels();
                    detail = detail.push(caption("Shown in the panel (pick one to three)"));
                    detail = detail.push(chips(
                        self.snap
                            .temps
                            .iter()
                            .map(|t| {
                                let on = chosen.contains(&t.label);
                                chip(t.label.clone(), on, Message::PanelSensor(t.label.clone(), !on))
                            })
                            .collect(),
                    ));
                }
                block = block.push(container(inset(detail)).padding([0, 0, 0, 34]));
            }
            rows.push(block.into());
        }

        let style_rows: Vec<Element<'_, Message>> = vec![
            row_setting("Combined", "One panel button that opens the overview", toggler(c.combined).on_toggle(Message::Combined).into()),
            row_setting("Labels", "Small CPU / GPU / MEM captions", toggler(c.show_labels).on_toggle(Message::ShowLabels).into()),
            row_setting("All white", "Use the panel's text color instead of the theme", toggler(c.panel_mono).on_toggle(Message::PanelMono).into()),
            row_setting("Animate graphs", "Scroll the panel graphs smoothly", toggler(c.animate_panel).on_toggle(Message::AnimatePanel).into()),
            row_setting(
                "Text size",
                "",
                container(mini_segmented(
                    [(TextSize::Small, "S"), (TextSize::Medium, "M"), (TextSize::Large, "L")]
                        .into_iter()
                        .map(|(t, l)| (l.to_string(), c.text_size == t, Message::TextSize(t)))
                        .collect(),
                ))
                .into(),
            ),
        ];

        column![preview, section("Items"), list_card(rows), section("Style"), list_card(style_rows)]
            .spacing(6)
            .into()
    }

    // -------------------------------------------------------- Appearance --

    fn appearance_page(&self) -> Element<'_, Message> {
        let c = &self.config;
        let colors = self.colors();

        let mut presets = widget::row::with_capacity(4).spacing(8);
        for p in Palette::ALL {
            let selected = c.palette == p;
            let strip = canvas(PaletteStrip(
                [Role::CpuUser, Role::Gpu, Role::MemApp, Role::MemCache, Role::NetDown, Role::NetUp]
                    .iter()
                    .map(|r| colors.default_for(p, *r))
                    .collect(),
            ))
            .width(Length::Fill)
            .height(Length::Fixed(14.0));
            let label = widget::text(p.name())
                .size(12)
                .font(if selected { cosmic::font::semibold() } else { cosmic::font::default() })
                .width(Length::Fill)
                .center();
            presets = presets.push(
                button::custom(column![strip, label].spacing(8).width(Length::Fill))
                    .width(Length::Fill)
                    .padding([10, 10, 8, 10])
                    .class(preset_style(selected))
                    .on_press(Message::Palette(p)),
            );
        }

        let mut role_rows: Vec<Element<'_, Message>> = Vec::with_capacity(Role::ALL.len());
        for r in Role::ALL {
            let current = c.color_override(r);
            let expanded = self.expanded_role == Some(r);
            let head = row_button(
                row![
                    dot(colors.get(c, r)),
                    widget::text(r.name()).size(13).width(Length::Fill),
                    widget::text(if current.is_some() { "Custom" } else { "Theme" })
                        .size(11)
                        .class(cosmic::theme::Text::Custom(dim)),
                    widget::icon::from_name(if expanded { "go-up-symbolic" } else { "go-down-symbolic" }).size(12),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
                Message::ExpandRole(if expanded { None } else { Some(r) }),
            );
            let mut block = widget::column::with_capacity(2).spacing(8).push(head);
            if expanded {
                let mut sw: Vec<Element<'_, Message>> = vec![chip("Theme".into(), current.is_none(), Message::SetColor(r, None))];
                for (i, col) in SWATCHES.iter().enumerate() {
                    sw.push(swatch(*col, current == Some(i), Message::SetColor(r, Some(i))));
                }
                block = block.push(inset(chips(sw)));
            }
            role_rows.push(block.into());
        }

        column![
            section("Color theme"),
            presets,
            row![section("Colors"), hspace(), button::text("Reset all").on_press(Message::ResetColors)].align_y(Alignment::End),
            list_card(role_rows),
            section("Motion"),
            list_card(vec![row_setting(
                "Animations",
                "Smoothly scrolling graphs and easing gauges in this popup",
                toggler(c.animations).on_toggle(Message::Animations).into()
            )]),
        ]
        .spacing(6)
        .into()
    }

    // ------------------------------------------------------------ Alerts --

    fn alerts_page(&self) -> Element<'_, Message> {
        let rules = &self.config.rules;
        let header = row![
            section("Rules"),
            hspace(),
            button::text("Send test").on_press(Message::TestNotification),
            button::suggested("Add rule").leading_icon(widget::icon::from_name("list-add-symbolic").size(14)).on_press(Message::AddRule),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        if rules.is_empty() {
            let empty = column![
                widget::icon::from_name("preferences-system-notifications-symbolic").size(32),
                widget::text("No alert rules yet").size(14).font(cosmic::font::semibold()),
                widget::text("Get a desktop notification when something needs attention — for example CPU above 90% for 30 seconds, or the system disk below 10% free.")
                    .size(11.5)
                    .align_x(Alignment::Center)
                    .class(cosmic::theme::Text::Custom(dim)),
            ]
            .spacing(8)
            .align_x(Alignment::Center)
            .width(Length::Fill);
            return column![header, card(container(empty).padding([12, 8]))].spacing(6).into();
        }

        let mut rows: Vec<Element<'_, Message>> = Vec::with_capacity(rules.len());
        for (i, r) in rules.iter().enumerate() {
            let editing = self.editing_rule == Some(i);
            let summary = widget::text(r.describe()).size(13);
            let summary = if r.enabled { summary } else { summary.class(cosmic::theme::Text::Custom(dim)) };
            let head = row![
                row_button(
                    row![
                        summary.width(Length::Fill),
                        widget::icon::from_name(if editing { "go-up-symbolic" } else { "go-down-symbolic" }).size(12)
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    Message::EditRule(if editing { None } else { Some(i) }),
                ),
                toggler(r.enabled).on_toggle(move |v| Message::RuleEnabled(i, v)),
            ]
            .spacing(6)
            .align_y(Alignment::Center);
            let mut block = widget::column::with_capacity(2).spacing(10).push(head);
            if editing {
                let thr = r.threshold;
                let editor = column![
                    caption("When"),
                    chips(Metric::ALL.iter().map(|m| chip(m.name().into(), r.metric == *m, Message::RuleMetric(i, *m))).collect()),
                    caption("Is"),
                    segmented(vec![
                        ("Above".into(), r.above, Message::RuleAbove(i, true)),
                        ("Below".into(), !r.above, Message::RuleAbove(i, false)),
                    ]),
                    row![
                        column![
                            caption(format!("Threshold ({})", r.metric.unit())),
                            spin_button(format!("{thr}{}", r.metric.unit()), thr, r.metric.step(), 0.0, r.metric.max(), move |v| {
                                Message::RuleThreshold(i, v)
                            }),
                        ]
                        .spacing(4)
                        .width(Length::Fill),
                        column![
                            caption("For at least"),
                            spin_button(format!("{} s", r.duration_s), r.duration_s, 5, 0, 3600, move |v| Message::RuleDuration(i, v)),
                        ]
                        .spacing(4)
                        .width(Length::Fill),
                    ]
                    .spacing(12),
                    row![
                        hspace(),
                        button::destructive("Delete rule")
                            .leading_icon(widget::icon::from_name("user-trash-symbolic").size(14))
                            .on_press(Message::DeleteRule(i)),
                    ],
                ]
                .spacing(8);
                block = block.push(inset(editor));
            }
            rows.push(block.into());
        }
        column![header, list_card(rows)].spacing(6).into()
    }

    // ----------------------------------------------------------- General --

    fn general_page(&self) -> Element<'_, Message> {
        let c = &self.config;

        let updates = list_card(vec![row_setting(
            "Update interval",
            "",
            mini_segmented(
                [(500u64, "0.5s"), (1000, "1s"), (2000, "2s"), (5000, "5s")]
                    .into_iter()
                    .map(|(ms, l)| (l.to_string(), c.interval_ms == ms, Message::Interval(ms)))
                    .collect(),
            ),
        )]);

        let units = list_card(vec![
            row_setting(
                "Temperature",
                "",
                mini_segmented(vec![
                    ("°C".into(), c.temp_unit == TempUnit::Celsius, Message::TempUnit(TempUnit::Celsius)),
                    ("°F".into(), c.temp_unit == TempUnit::Fahrenheit, Message::TempUnit(TempUnit::Fahrenheit)),
                ]),
            ),
            row_setting(
                "Network speed",
                "",
                mini_segmented(vec![
                    ("MB/s".into(), c.net_unit == NetUnit::Bytes, Message::NetUnit(NetUnit::Bytes)),
                    ("Mbps".into(), c.net_unit == NetUnit::Bits, Message::NetUnit(NetUnit::Bits)),
                ]),
            ),
        ]);

        let mut ifaces = vec![chip("All interfaces".into(), c.net_iface.is_none(), Message::NetIface(None))];
        for i in &self.snap.net.ifaces {
            ifaces.push(chip(i.clone(), c.net_iface.as_deref() == Some(i), Message::NetIface(Some(i.clone()))));
        }
        let network = list_card(vec![column![
            widget::text("Interface").size(13),
            caption("Which connection the network graphs and rates follow"),
            container(chips(ifaces)).padding([6, 0, 0, 0]),
        ]
        .spacing(2)
        .into()]);

        let procs = list_card(vec![
            row_setting(
                "Show top apps",
                "In the CPU, GPU, Memory and Disks tabs",
                toggler(c.show_processes).on_toggle(Message::ShowProcesses).into(),
            ),
            row_setting(
                "Apps to list",
                "",
                spin_button(format!("{}", c.process_count), c.process_count, 1, 3, 10, Message::ProcessCount).into(),
            ),
        ]);

        // System monitor app picker.
        let custom = c.monitor_command.is_some();
        let check = |on: bool| -> Element<'_, Message> {
            if on {
                widget::icon::from_name("object-select-symbolic").size(14).into()
            } else {
                widget::Space::new().width(Length::Fixed(14.0)).into()
            }
        };
        let auto_selected = !custom && c.monitor_app.is_none();
        let mut monitor_rows: Vec<Element<'_, Message>> = Vec::new();
        for (idx, a) in self.monitor_apps.iter().enumerate() {
            let selected = !custom && (c.monitor_app.as_deref() == Some(a.id.as_str()) || (auto_selected && idx == 0));
            let icon: Element<'_, Message> = match &a.icon {
                Some(i) => widget::icon::from_name(i.as_str()).size(20).into(),
                None => widget::icon::from_name("utilities-system-monitor-symbolic").size(20).into(),
            };
            monitor_rows.push(row_button(
                row![
                    icon,
                    column![
                        widget::text(a.name.clone()).size(13),
                        widget::text(if auto_selected && idx == 0 { "Default".to_string() } else { a.id.clone() })
                            .size(11)
                            .class(cosmic::theme::Text::Custom(dim)),
                    ]
                    .spacing(1)
                    .width(Length::Fill),
                    check(selected),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
                Message::MonitorApp(Some(a.id.clone())),
            ));
        }
        let mut custom_block = widget::column::with_capacity(2).spacing(8).push(row_button(
            row![
                widget::icon::from_name("utilities-terminal-symbolic").size(20),
                column![
                    widget::text("Custom command").size(13),
                    widget::text("Run any command line").size(11).class(cosmic::theme::Text::Custom(dim)),
                ]
                .spacing(1)
                .width(Length::Fill),
                check(custom),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            Message::MonitorCustom,
        ));
        if custom {
            custom_block = custom_block.push(
                widget::text_input("e.g. flatpak run io.missioncenter.MissionCenter", c.monitor_command.clone().unwrap_or_default())
                    .on_input(Message::MonitorCommand)
                    .width(Length::Fill),
            );
        }
        monitor_rows.push(custom_block.into());

        let about = list_card(vec![stat_list(vec![
            ("Host", self.snap.hostname.clone()),
            ("System", self.snap.os.clone()),
            ("Kernel", self.snap.kernel.clone()),
            ("Bettermon", env!("CARGO_PKG_VERSION").to_string()),
        ])]);

        column![
            section("System monitor app"),
            list_card(monitor_rows),
            section("Updates"),
            updates,
            section("Units"),
            units,
            section("Network"),
            network,
            section("Process lists"),
            procs,
            section("About"),
            about,
        ]
        .spacing(6)
        .into()
    }
}

/// Tile style for the color-theme picker: card-like, accent outline when selected.
fn preset_style(selected: bool) -> cosmic::theme::Button {
    let style = move |hover: bool, t: &cosmic::Theme| {
        let cos = t.cosmic();
        let on: Color = cos.background(false).on.into();
        let accent: Color = cos.accent_color().into();
        let mut s = button::Style::new();
        s.border_radius = cos.corner_radii.radius_m.into();
        s.text_color = Some(on);
        if selected {
            s.background = Some(with_alpha(accent, 0.12).into());
            s.border_width = 2.0;
            s.border_color = accent;
        } else {
            s.background = Some(with_alpha(on, if hover { 0.08 } else { 0.045 }).into());
            s.border_width = 1.0;
            s.border_color = with_alpha(on, if hover { 0.14 } else { 0.07 });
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
