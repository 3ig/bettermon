//! Shared building blocks for the popup: cards, captions, segmented
//! controls, legends, stat grids and process lists.

use cosmic::iced::widget::text::{LineHeight, Style as TextStyle};
use cosmic::iced::widget::{column, row};
use cosmic::iced::{Alignment, Color, Length};
use cosmic::iced::advanced::text::{Ellipsize, EllipsizeHeightLimit, Wrapping};
use cosmic::iced::widget::space::horizontal as hspace;
use cosmic::widget::{self, button, canvas, container};
use cosmic::{Element, Theme};

use crate::app::Message;
use crate::charts::{Bar, Dot, Swatch, with_alpha};

pub fn dim(t: &Theme) -> TextStyle {
    let on: Color = t.cosmic().background(false).on.into();
    TextStyle { color: Some(with_alpha(on, 0.6)), selected_fill: Color::TRANSPARENT, selected_text_color: None }
}

pub fn caption<'a>(s: impl Into<String>) -> Element<'a, Message> {
    widget::text(s.into()).size(11).class(cosmic::theme::Text::Custom(dim)).into()
}

pub fn title<'a>(s: impl Into<String>) -> Element<'a, Message> {
    widget::text(s.into()).size(13).font(cosmic::font::semibold()).into()
}

pub fn big_value<'a>(s: String) -> Element<'a, Message> {
    widget::text(s).size(30).font(cosmic::font::semibold()).line_height(LineHeight::Relative(1.0)).into()
}

pub fn header<'a>(title: &'static str, subtitle: String, right: Element<'a, Message>) -> Element<'a, Message> {
    row![
        column![
            widget::text(title).size(16).font(cosmic::font::bold()),
            widget::text(subtitle)
                .size(11)
                .wrapping(Wrapping::None)
                .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)))
                .class(cosmic::theme::Text::Custom(dim)),
        ]
        .spacing(1)
        .width(Length::Fill),
        right,
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

fn card_style(t: &Theme) -> container::Style {
    let cos = t.cosmic();
    let on: Color = cos.background(false).on.into();
    container::Style {
        background: Some(with_alpha(on, 0.045).into()),
        border: cosmic::iced::Border { radius: cos.corner_radii.radius_m.into(), width: 1.0, color: with_alpha(on, 0.06) },
        ..Default::default()
    }
}

pub fn card<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(content)
        .padding(14)
        .width(Length::Fill)
        .class(cosmic::theme::Container::custom(card_style))
        .into()
}

/// A card that is also a button (Overview tiles).
pub fn card_button<'a>(content: impl Into<Element<'a, Message>>, msg: Message) -> Element<'a, Message> {
    let style = |hover: bool, t: &Theme| {
        let cos = t.cosmic();
        let on: Color = cos.background(false).on.into();
        let mut s = button::Style::new();
        s.border_radius = cos.corner_radii.radius_m.into();
        s.background = Some(with_alpha(on, if hover { 0.08 } else { 0.045 }).into());
        s.border_width = 1.0;
        s.border_color = with_alpha(on, if hover { 0.12 } else { 0.06 });
        s.text_color = Some(on);
        s.icon_color = Some(on);
        s
    };
    button::custom(content)
        .padding(12)
        .width(Length::Fill)
        .class(cosmic::theme::Button::Custom {
            active: Box::new(move |_, t| style(false, t)),
            disabled: Box::new(move |t| style(false, t)),
            hovered: Box::new(move |_, t| style(true, t)),
            pressed: Box::new(move |_, t| style(true, t)),
        })
        .on_press(msg)
        .into()
}

pub fn seg_style(active: bool) -> cosmic::theme::Button {
    let style = move |hover: bool, t: &Theme| {
        let cos = t.cosmic();
        let on: Color = cos.background(false).on.into();
        let mut s = button::Style::new();
        s.border_radius = cos.corner_radii.radius_s.into();
        if active {
            s.background = Some(Color::from(cos.background(false).base).into());
            s.text_color = Some(on);
            s.icon_color = Some(on);
            s.border_width = 1.0;
            s.border_color = with_alpha(on, 0.10);
        } else {
            s.background = if hover { Some(with_alpha(on, 0.07).into()) } else { None };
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

fn track_style(t: &Theme) -> container::Style {
    let on: Color = t.cosmic().background(false).on.into();
    container::Style {
        background: Some(with_alpha(on, 0.06).into()),
        border: cosmic::iced::Border { radius: t.cosmic().corner_radii.radius_m.into(), ..Default::default() },
        ..Default::default()
    }
}

/// iOS-style segmented control. Items fill the available width.
pub fn segmented<'a>(items: Vec<(String, bool, Message)>) -> Element<'a, Message> {
    let mut r = widget::row::with_capacity(items.len()).spacing(2);
    for (label, active, msg) in items {
        r = r.push(
            button::custom(
                widget::text(label)
                    .size(12)
                    .font(if active { cosmic::font::semibold() } else { cosmic::font::default() })
                    .center()
                    .width(Length::Fill),
            )
            .width(Length::Fill)
            .padding([5, 4])
            .class(seg_style(active))
            .on_press(msg),
        );
    }
    container(r).padding(3).class(cosmic::theme::Container::custom(track_style)).into()
}

/// Compact segmented control that shrinks to its content (range picker).
pub fn mini_segmented<'a>(items: Vec<(String, bool, Message)>) -> Element<'a, Message> {
    let mut r = widget::row::with_capacity(items.len()).spacing(1);
    for (label, active, msg) in items {
        r = r.push(
            button::custom(widget::text(label).size(10.5).font(if active { cosmic::font::semibold() } else { cosmic::font::default() }))
                .padding([2, 7])
                .class(seg_style(active))
                .on_press(msg),
        );
    }
    container(r).padding(2).class(cosmic::theme::Container::custom(track_style)).into()
}

/// A pill-shaped toggle chip.
pub fn chip<'a>(label: String, active: bool, msg: Message) -> Element<'a, Message> {
    let style = move |hover: bool, t: &Theme| {
        let cos = t.cosmic();
        let on: Color = cos.background(false).on.into();
        let accent: Color = cos.accent_color().into();
        let mut s = button::Style::new();
        s.border_radius = 999.0.into();
        s.border_width = 1.0;
        if active {
            s.background = Some(with_alpha(accent, 0.22).into());
            s.border_color = with_alpha(accent, 0.7);
            s.text_color = Some(on);
        } else {
            s.background = Some(with_alpha(on, if hover { 0.08 } else { 0.04 }).into());
            s.border_color = with_alpha(on, 0.10);
            s.text_color = Some(with_alpha(on, 0.8));
        }
        s
    };
    button::custom(widget::text(label).size(11.5))
        .padding([4, 10])
        .class(cosmic::theme::Button::Custom {
            active: Box::new(move |_, t| style(false, t)),
            disabled: Box::new(move |t| style(false, t)),
            hovered: Box::new(move |_, t| style(true, t)),
            pressed: Box::new(move |_, t| style(true, t)),
        })
        .on_press(msg)
        .into()
}

pub fn chips<'a>(items: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    widget::flex_row(items).column_spacing(6).row_spacing(6).into()
}

pub fn swatch<'a>(color: Color, selected: bool, msg: Message) -> Element<'a, Message> {
    button::custom(canvas(Swatch { color, selected }).width(Length::Fixed(20.0)).height(Length::Fixed(20.0)))
        .padding(0)
        .class(cosmic::theme::Button::Transparent)
        .on_press(msg)
        .into()
}

pub fn dot<'a>(color: Color) -> Element<'a, Message> {
    canvas(Dot(color)).width(Length::Fixed(8.0)).height(Length::Fixed(8.0)).into()
}

pub fn legend<'a>(color: Color, label: &'static str, value: String) -> Element<'a, Message> {
    row![
        dot(color),
        widget::text(label).size(11).class(cosmic::theme::Text::Custom(dim)),
        widget::text(value).size(11).font(cosmic::font::semibold()),
    ]
    .spacing(5)
    .align_y(Alignment::Center)
    .into()
}

pub fn legend_row<'a>(color: Option<Color>, label: &'static str, value: String) -> Element<'a, Message> {
    row![
        match color {
            Some(c) => dot(c),
            None => widget::Space::new().width(Length::Fixed(8.0)).into(),
        },
        widget::text(label).size(12).class(cosmic::theme::Text::Custom(dim)),
        hspace(),
        widget::text(value).size(12).font(cosmic::font::semibold()),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

pub fn stat_grid<'a>(items: Vec<(&'static str, String)>) -> Element<'a, Message> {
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
        for _ in chunk.len()..3 {
            r = r.push(widget::Space::new().width(Length::Fill));
        }
        rows = rows.push(r);
    }
    rows.into()
}

pub fn stat_list<'a>(items: Vec<(&'static str, String)>) -> Element<'a, Message> {
    let mut col = widget::column::with_capacity(items.len()).spacing(10);
    for (label, value) in items {
        col = col.push(
            row![
                widget::text(label).size(12).class(cosmic::theme::Text::Custom(dim)),
                hspace(),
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

pub fn bar<'a>(segments: Vec<(f32, Color)>, height: f32) -> Element<'a, Message> {
    canvas(Bar { segments }).width(Length::Fill).height(Length::Fixed(height)).into()
}

/// Ranked list: name, relative bar, value.
pub fn ranked_list<'a>(title_text: &'static str, items: Vec<(String, f32, String)>, color: Color) -> Element<'a, Message> {
    let max = items.iter().map(|i| i.1).fold(0.0f32, f32::max).max(1e-6);
    let mut col = widget::column::with_capacity(items.len() + 1).spacing(10).push(title(title_text));
    if items.is_empty() {
        col = col.push(caption("Nothing to show yet…"));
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
                    .width(Length::Fixed(70.0))
                    .align_x(Alignment::End),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        );
    }
    col.into()
}

// ---------------------------------------------------------------------------
// Settings building blocks
// ---------------------------------------------------------------------------

/// Small uppercase heading above a group of settings.
pub fn section<'a>(label: &'static str) -> Element<'a, Message> {
    container(
        widget::text(label.to_uppercase())
            .size(10.5)
            .font(cosmic::font::bold())
            .class(cosmic::theme::Text::Custom(dim)),
    )
    .padding([6, 6, 0, 6])
    .into()
}

fn divider_style(t: &Theme) -> container::Style {
    let on: Color = t.cosmic().background(false).on.into();
    container::Style { background: Some(with_alpha(on, 0.07).into()), ..Default::default() }
}

/// A card holding rows separated by hairline dividers (COSMIC/macOS list).
pub fn list_card<'a>(rows: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let n = rows.len();
    let mut col = widget::column::with_capacity(n * 2);
    for (i, r) in rows.into_iter().enumerate() {
        col = col.push(container(r).padding([10, 14]).width(Length::Fill));
        if i + 1 < n {
            col = col.push(
                container(widget::Space::new().height(Length::Fixed(1.0)).width(Length::Fill))
                    .padding([0, 14])
                    .class(cosmic::theme::Container::custom(divider_style))
                    .height(Length::Fixed(1.0)),
            );
        }
    }
    container(col)
        .width(Length::Fill)
        .class(cosmic::theme::Container::custom(card_style))
        .into()
}

/// A recessed area used for expanded options inside a list row.
pub fn inset<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(content)
        .padding(12)
        .width(Length::Fill)
        .class(cosmic::theme::Container::custom(|t| {
            let cos = t.cosmic();
            let on: Color = cos.background(false).on.into();
            container::Style {
                background: Some(with_alpha(on, 0.035).into()),
                border: cosmic::iced::Border { radius: cos.corner_radii.radius_s.into(), width: 1.0, color: with_alpha(on, 0.05) },
                ..Default::default()
            }
        }))
        .into()
}

/// Segmented control whose labels never wrap (for many short options).
pub fn segmented_tight<'a>(items: Vec<(String, bool, Message)>) -> Element<'a, Message> {
    let mut r = widget::row::with_capacity(items.len()).spacing(2);
    for (label, active, msg) in items {
        r = r.push(
            button::custom(
                widget::text(label)
                    .size(11.5)
                    .wrapping(Wrapping::None)
                    .font(if active { cosmic::font::semibold() } else { cosmic::font::default() })
                    .center()
                    .width(Length::Fill),
            )
            .width(Length::Fill)
            .padding([5, 2])
            .class(seg_style(active))
            .on_press(msg),
        );
    }
    container(r).padding(3).class(cosmic::theme::Container::custom(track_style)).into()
}

/// Borderless icon button that visibly dims when it can't be used.
pub fn icon_btn<'a>(icon: &'static str, msg: Option<Message>) -> Element<'a, Message> {
    let enabled = msg.is_some();
    let style = move |hover: bool, t: &Theme| {
        let cos = t.cosmic();
        let on: Color = cos.background(false).on.into();
        let mut s = button::Style::new();
        s.border_radius = cos.corner_radii.radius_s.into();
        s.background = if hover && enabled { Some(with_alpha(on, 0.08).into()) } else { None };
        let a = if enabled { 0.75 } else { 0.18 };
        s.icon_color = Some(with_alpha(on, a));
        s.text_color = Some(with_alpha(on, a));
        s
    };
    let b = button::custom(widget::icon::from_name(icon).size(14)).padding(4).class(cosmic::theme::Button::Custom {
        active: Box::new(move |_, t| style(false, t)),
        disabled: Box::new(move |t| style(false, t)),
        hovered: Box::new(move |_, t| style(true, t)),
        pressed: Box::new(move |_, t| style(true, t)),
    });
    match msg {
        Some(m) => b.on_press(m).into(),
        None => b.into(),
    }
}

/// A whole-row button with no chrome except a soft hover.
pub fn row_button<'a>(content: impl Into<Element<'a, Message>>, msg: Message) -> Element<'a, Message> {
    let style = |hover: bool, t: &Theme| {
        let cos = t.cosmic();
        let on: Color = cos.background(false).on.into();
        let mut s = button::Style::new();
        s.border_radius = cos.corner_radii.radius_s.into();
        s.background = if hover { Some(with_alpha(on, 0.05).into()) } else { None };
        s.text_color = Some(on);
        s.icon_color = Some(with_alpha(on, 0.6));
        s
    };
    button::custom(content)
        .width(Length::Fill)
        .padding([4, 6])
        .class(cosmic::theme::Button::Custom {
            active: Box::new(move |_, t| style(false, t)),
            disabled: Box::new(move |t| style(false, t)),
            hovered: Box::new(move |_, t| style(true, t)),
            pressed: Box::new(move |_, t| style(true, t)),
        })
        .on_press(msg)
        .into()
}

/// Label (+ optional description) on the left, control on the right.
pub fn row_setting<'a>(label: &'static str, desc: &'static str, control: Element<'a, Message>) -> Element<'a, Message> {
    let mut text = widget::column::with_capacity(2).spacing(1).width(Length::Fill).push(widget::text(label).size(13));
    if !desc.is_empty() {
        text = text.push(widget::text(desc).size(11).class(cosmic::theme::Text::Custom(dim)));
    }
    row![text, control].spacing(12).align_y(Alignment::Center).into()
}

/// The fake panel strip behind the live preview.
pub fn panel_strip<'a>(content: Element<'a, Message>) -> Element<'a, Message> {
    container(content)
        .padding([4, 8])
        .width(Length::Fill)
        .center_x(Length::Fill)
        .class(cosmic::theme::Container::custom(|t| {
            let cos = t.cosmic();
            let on: Color = cos.background(false).on.into();
            let bg: Color = cos.background(false).base.into();
            container::Style {
                background: Some(Color { a: 0.9, ..bg }.into()),
                border: cosmic::iced::Border { radius: cos.corner_radii.radius_s.into(), width: 1.0, color: with_alpha(on, 0.08) },
                ..Default::default()
            }
        }))
        .into()
}
