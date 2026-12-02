//! Canvas-drawn visuals: interactive history graphs (with hover crosshair and
//! tooltip), ring gauges, stacked bars, per-core meters and panel sparklines.

use cosmic::iced::mouse;
use cosmic::iced::widget::canvas::{self, Event, Frame, Geometry, LineCap, LineDash, Path, Stroke, Text, gradient};
use cosmic::iced::{Color, Pixels, Point, Radians, Rectangle, Size};
use cosmic::{Renderer, Theme};

pub fn with_alpha(c: Color, a: f32) -> Color {
    Color { a, ..c }
}

pub fn on_color(theme: &Theme) -> Color {
    theme.cosmic().background(false).on.into()
}

fn grid_color(theme: &Theme) -> Color {
    with_alpha(on_color(theme), 0.07)
}

fn track_color(theme: &Theme) -> Color {
    with_alpha(on_color(theme), 0.10)
}

fn area_path(points: &[Point], baseline: f32) -> Path {
    Path::new(|b| {
        if let (Some(first), Some(last)) = (points.first(), points.last()) {
            b.move_to(Point::new(first.x, baseline));
            for p in points {
                b.line_to(*p);
            }
            b.line_to(Point::new(last.x, baseline));
            b.close();
        }
    })
}

fn line_path(points: &[Point]) -> Path {
    Path::new(|b| {
        if let Some(first) = points.first() {
            b.move_to(*first);
            for p in &points[1..] {
                b.line_to(*p);
            }
        }
    })
}

fn draw_area(frame: &mut Frame<Renderer>, pts: &[Point], color: Color, edge: f32, baseline: f32, line: f32) {
    if pts.len() < 2 {
        return;
    }
    // Anchor the gradient to the curve's own peak so that low values still
    // get a visible fill instead of the transparent tail of a full-height ramp.
    let peak = pts
        .iter()
        .map(|p| p.y)
        .fold(baseline, |acc, y| if (y - baseline).abs() > (acc - baseline).abs() { y } else { acc });
    // `edge` is the side the area grows toward; keep a minimum ramp length.
    let dir = (edge - baseline).signum();
    let peak = if (peak - baseline).abs() < 8.0 { baseline + 8.0 * dir } else { peak };
    let fill = gradient::Linear::new(Point::new(0.0, peak), Point::new(0.0, baseline))
        .add_stop(0.0, with_alpha(color, 0.50))
        .add_stop(1.0, with_alpha(color, 0.10));
    frame.fill(&area_path(pts, baseline), fill);
    if line > 0.0 {
        frame.stroke(
            &line_path(pts),
            Stroke::default().with_color(color).with_width(line).with_line_cap(LineCap::Round),
        );
    }
}

// ---------------------------------------------------------------------------
// Interactive history graph
// ---------------------------------------------------------------------------

pub struct Series {
    pub values: Vec<f32>,
    pub color: Color,
    pub label: &'static str,
}

pub struct Graph {
    pub series: Vec<Series>,
    /// Draw series on top of each other.
    pub stacked: bool,
    /// First series above a midline, second mirrored below it.
    pub mirror: bool,
    /// Fixed maximum, or `None` to autoscale.
    pub max: Option<f32>,
    /// Number of x positions spanning the width.
    pub slots: usize,
    /// Seconds the full window covers (for "Ns ago" in the tooltip).
    pub span_secs: f32,
    /// Progress (0..=1) toward the next sample; the graph scrolls left by
    /// this fraction of a step so motion is continuous between samples.
    pub phase: f32,
    pub fmt: Box<dyn Fn(f32) -> String>,
}

#[derive(Default)]
pub struct HoverState {
    hover: Option<Point>,
}

/// Clip a polyline to [x0, x1], interpolating the boundary crossings.
fn clip_x(pts: Vec<Point>, x0: f32, x1: f32) -> Vec<Point> {
    let mut out = Vec::with_capacity(pts.len());
    for w in 0..pts.len() {
        let p = pts[w];
        let inside = p.x >= x0 && p.x <= x1;
        if w > 0 {
            let q = pts[w - 1];
            let lerp = |x: f32| {
                let t = (x - q.x) / (p.x - q.x);
                Point::new(x, q.y + (p.y - q.y) * t)
            };
            if q.x < x0 && p.x > x0 {
                out.push(lerp(x0));
            }
            if q.x < x1 && p.x > x1 {
                out.push(lerp(x1));
            }
        }
        if inside {
            out.push(p);
        }
    }
    out
}

impl Graph {
    fn geometry(&self, len: usize, width: f32) -> (f32, f32, f32) {
        let n = self.slots.max(2);
        let step = width / (n - 1) as f32;
        let start = n as f32 - len as f32;
        let shift = (1.0 - self.phase.clamp(0.0, 1.0)) * step;
        (step, start, shift)
    }

    fn x_of(&self, i: usize, len: usize, width: f32) -> f32 {
        let (step, start, shift) = self.geometry(len, width);
        (start + i as f32) * step + shift
    }

    fn index_at(&self, x: f32, width: f32) -> Option<usize> {
        let len = self.series.first()?.values.len();
        let (step, start, shift) = self.geometry(len, width);
        let i = ((x - shift) / step - start).round();
        (i >= 0.0 && (i as usize) < len).then_some(i as usize).filter(|i| {
            let xi = self.x_of(*i, len, width);
            xi >= 0.0 && xi <= width
        })
    }

    fn y_of(v: f32, max: f32, size: Size, top_pad: f32) -> f32 {
        size.height - (v / max).clamp(0.0, 1.0) * (size.height - top_pad)
    }

    fn points(&self, values: &[f32], max: f32, size: Size, top_pad: f32) -> Vec<Point> {
        let len = values.len();
        let pts = values
            .iter()
            .enumerate()
            .map(|(i, v)| Point::new(self.x_of(i, len, size.width), Self::y_of(*v, max, size, top_pad)))
            .collect();
        clip_x(pts, 0.0, size.width)
    }
}

impl<M> canvas::Program<M, Theme, Renderer> for Graph {
    type State = HoverState;

    fn update(
        &self,
        state: &mut HoverState,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<M>> {
        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let pos = cursor.position_in(bounds);
                if pos != state.hover {
                    state.hover = pos;
                    return Some(canvas::Action::request_redraw());
                }
            }
            Event::Mouse(mouse::Event::CursorLeft) if state.hover.is_some() => {
                state.hover = None;
                return Some(canvas::Action::request_redraw());
            }
            _ => {}
        }
        None
    }

    fn draw(
        &self,
        state: &HoverState,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry<Renderer>> {
        let mut frame = Frame::new(renderer, bounds.size());
        let size = bounds.size();
        let g = grid_color(theme);

        let rows = if self.mirror { 2 } else { 4 };
        for i in 1..rows {
            let y = (size.height * i as f32 / rows as f32).round() + 0.5;
            frame.stroke(
                &Path::line(Point::new(0.0, y), Point::new(size.width, y)),
                Stroke::default().with_color(g).with_width(1.0),
            );
        }

        let auto = |vals: &mut dyn Iterator<Item = f32>| (vals.fold(0.0, f32::max) * 1.15).max(1e-6);
        let hover_i = state.hover.and_then(|h| self.index_at(h.x, size.width));

        if self.mirror && self.series.len() >= 2 {
            let (a, b) = (&self.series[0], &self.series[1]);
            let max = self
                .max
                .unwrap_or_else(|| auto(&mut a.values.iter().chain(b.values.iter()).copied()).max(1024.0));
            let mid = (size.height / 2.0).round();
            let half = Size::new(size.width, mid - 1.0);
            let up = self.points(&a.values, max, half, 1.0);
            draw_area(&mut frame, &up, a.color, 0.0, half.height, 1.5);
            let flip = |p: Point| Point::new(p.x, size.height - p.y);
            let down: Vec<Point> = self.points(&b.values, max, half, 1.0).into_iter().map(flip).collect();
            draw_area(&mut frame, &down, b.color, size.height, size.height - half.height, 1.5);
            frame.stroke(
                &Path::line(Point::new(0.0, mid + 0.5), Point::new(size.width, mid + 0.5)),
                Stroke::default().with_color(with_alpha(on_color(theme), 0.12)).with_width(1.0),
            );
            if let Some(i) = hover_i {
                let x = self.x_of(i, a.values.len(), size.width);
                self.draw_crosshair(&mut frame, theme, x, size);
                dot(&mut frame, Point::new(x, Self::y_of(a.values[i], max, half, 1.0)), a.color, theme);
                if let Some(v) = b.values.get(i) {
                    dot(&mut frame, flip(Point::new(x, Self::y_of(*v, max, half, 1.0))), b.color, theme);
                }
                self.draw_tooltip(&mut frame, theme, x, i, size);
            }
            return vec![frame.into_geometry()];
        }

        let max = self.max.unwrap_or_else(|| {
            if self.stacked {
                let len = self.series.iter().map(|s| s.values.len()).max().unwrap_or(0);
                auto(&mut (0..len).map(|i| self.series.iter().map(|s| s.values.get(i).copied().unwrap_or(0.0)).sum()))
            } else {
                auto(&mut self.series.iter().flat_map(|s| s.values.iter().copied()))
            }
        });

        let mut cumulative: Vec<Vec<f32>> = Vec::new();
        let mut running: Vec<f32> = Vec::new();
        for s in &self.series {
            if self.stacked {
                if running.len() < s.values.len() {
                    running.resize(s.values.len(), 0.0);
                }
                for (i, v) in s.values.iter().enumerate() {
                    running[i] += v;
                }
                cumulative.push(running.clone());
            } else {
                cumulative.push(s.values.clone());
            }
        }
        // Stacked: draw the top layer first so lower layers sit in front.
        for (i, s) in self.series.iter().enumerate().rev() {
            let pts = self.points(&cumulative[i], max, size, 2.0);
            draw_area(&mut frame, &pts, s.color, 0.0, size.height, 1.5);
        }

        if let Some(i) = hover_i {
            let len = cumulative.first().map(|c| c.len()).unwrap_or(0);
            let x = self.x_of(i, len, size.width);
            self.draw_crosshair(&mut frame, theme, x, size);
            for (si, s) in self.series.iter().enumerate() {
                if let Some(v) = cumulative[si].get(i) {
                    dot(&mut frame, Point::new(x, Self::y_of(*v, max, size, 2.0)), s.color, theme);
                }
            }
            self.draw_tooltip(&mut frame, theme, x, i, size);
        }

        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, state: &HoverState, _: Rectangle, _: mouse::Cursor) -> mouse::Interaction {
        if state.hover.is_some() { mouse::Interaction::Crosshair } else { mouse::Interaction::default() }
    }
}

fn dot(frame: &mut Frame<Renderer>, p: Point, color: Color, theme: &Theme) {
    let bg: Color = theme.cosmic().background(false).base.into();
    frame.fill(&Path::circle(p, 4.5), bg);
    frame.fill(&Path::circle(p, 3.0), color);
}

impl Graph {
    fn draw_crosshair(&self, frame: &mut Frame<Renderer>, theme: &Theme, x: f32, size: Size) {
        frame.stroke(
            &Path::line(Point::new(x.round() + 0.5, 0.0), Point::new(x.round() + 0.5, size.height)),
            Stroke {
                line_dash: LineDash { segments: &[3.0, 3.0], offset: 0 },
                ..Stroke::default().with_color(with_alpha(on_color(theme), 0.35)).with_width(1.0)
            },
        );
    }

    fn draw_tooltip(&self, frame: &mut Frame<Renderer>, theme: &Theme, x: f32, i: usize, size: Size) {
        let len = self.series.first().map(|s| s.values.len()).unwrap_or(0);
        let ago = (len.saturating_sub(1 + i)) as f32 * self.span_secs / (self.slots.max(2) - 1) as f32;
        let when = if ago < 1.0 {
            "now".to_string()
        } else if ago < 90.0 {
            format!("{ago:.0}s ago")
        } else {
            format!("{:.0}m ago", ago / 60.0)
        };
        let lines: Vec<(String, Option<Color>)> = self
            .series
            .iter()
            .map(|s| (format!("{}  {}", s.label, (self.fmt)(s.values.get(i).copied().unwrap_or(0.0))), Some(s.color)))
            .chain(std::iter::once((when, None)))
            .collect();

        let cw = 6.4;
        let lh = 15.0;
        let w = lines.iter().map(|(t, c)| t.chars().count() as f32 * cw + if c.is_some() { 14.0 } else { 0.0 }).fold(0.0, f32::max) + 16.0;
        let h = lines.len() as f32 * lh + 10.0;
        let mut bx = x + 10.0;
        if bx + w > size.width {
            bx = x - 10.0 - w;
        }
        let bx = bx.max(0.0);
        let by = 4.0;
        let cos = theme.cosmic();
        let bg: Color = cos.background(false).component.base.into();
        let on = on_color(theme);
        frame.fill(
            &Path::rounded_rectangle(Point::new(bx, by), Size::new(w, h), 6.0.into()),
            with_alpha(bg, 0.96),
        );
        frame.stroke(
            &Path::rounded_rectangle(Point::new(bx, by), Size::new(w, h), 6.0.into()),
            Stroke::default().with_color(with_alpha(on, 0.12)).with_width(1.0),
        );
        for (li, (t, c)) in lines.into_iter().enumerate() {
            let y = by + 5.0 + li as f32 * lh;
            let mut tx = bx + 8.0;
            if let Some(c) = c {
                frame.fill(&Path::circle(Point::new(tx + 3.0, y + lh / 2.0), 3.0), c);
                tx += 14.0;
            }
            frame.fill_text(Text {
                content: t,
                position: Point::new(tx, y + 1.0),
                color: if c.is_some() { on } else { with_alpha(on, 0.6) },
                size: Pixels(11.0),
                font: cosmic::font::semibold(),
                ..Text::default()
            });
        }
    }
}

// ---------------------------------------------------------------------------
// Ring gauge
// ---------------------------------------------------------------------------

pub struct Ring {
    /// Stacked segments (fraction, color), drawn clockwise from 12 o'clock.
    pub segments: Vec<(f32, Color)>,
    pub thickness: f32,
}

impl<M> canvas::Program<M, Theme, Renderer> for Ring {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, theme: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry<Renderer>> {
        let mut frame = Frame::new(renderer, bounds.size());
        let c = frame.center();
        let r = bounds.width.min(bounds.height) / 2.0 - self.thickness / 2.0 - 0.5;
        frame.stroke(&Path::circle(c, r), Stroke::default().with_color(track_color(theme)).with_width(self.thickness));
        let start0 = -std::f32::consts::FRAC_PI_2;
        let mut acc = 0.0f32;
        let n = self.segments.iter().filter(|s| s.0 > 0.002).count();
        let mut drawn = 0;
        for (frac, color) in &self.segments {
            let frac = frac.clamp(0.0, 1.0 - acc);
            if frac <= 0.002 {
                continue;
            }
            drawn += 1;
            let a0 = start0 + acc * std::f32::consts::TAU;
            let a1 = start0 + (acc + frac) * std::f32::consts::TAU;
            let path = Path::new(|b| {
                b.arc(canvas::path::Arc { center: c, radius: r, start_angle: Radians(a0), end_angle: Radians(a1) })
            });
            frame.stroke(
                &path,
                Stroke::default()
                    .with_color(*color)
                    .with_width(self.thickness)
                    .with_line_cap(if drawn == n && acc + frac < 0.995 { LineCap::Round } else { LineCap::Butt }),
            );
            acc += frac;
        }
        vec![frame.into_geometry()]
    }
}

/// Radius with only some corners rounded.
fn corners(tl: f32, tr: f32, br: f32, bl: f32) -> cosmic::iced::border::Radius {
    cosmic::iced::border::Radius { top_left: tl, top_right: tr, bottom_right: br, bottom_left: bl }
}

/// A vertical meter drawn as two non-overlapping pieces: the empty track on
/// top and the fill below. Drawing the track *behind* the fill instead
/// leaves a light anti-aliased halo around the fill's rounded corners.
fn vmeter(frame: &mut Frame<Renderer>, x: f32, w: f32, height: f32, frac: f32, r: f32, track: Option<Color>, fill: impl Into<canvas::Fill> + Clone) {
    let h = (frac.clamp(0.0, 1.0) * height).round();
    let split = height - h;
    let full = split <= 0.5;
    if let Some(t) = track {
        if split > 0.5 {
            // Track rounds at the top always, at the bottom only when empty.
            let rb = if h < 0.5 { r } else { 0.0 };
            frame.fill(&Path::rounded_rectangle(Point::new(x, 0.0), Size::new(w, split), corners(r, r, rb, rb)), t);
        }
    }
    if h >= 0.5 {
        let rt = if full || track.is_none() { r.min(h / 2.0) } else { 0.0 };
        let rb = r.min(h / 2.0);
        frame.fill(&Path::rounded_rectangle(Point::new(x, split), Size::new(w, h), corners(rt, rt, rb, rb)), fill);
    }
}

// ---------------------------------------------------------------------------
// Horizontal stacked bar (rounded)
// ---------------------------------------------------------------------------

pub struct Bar {
    pub segments: Vec<(f32, Color)>,
}

impl<M> canvas::Program<M, Theme, Renderer> for Bar {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, theme: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry<Renderer>> {
        let mut frame = Frame::new(renderer, bounds.size());
        let h = bounds.height;
        let r = h / 2.0;
        let total: f32 = self.segments.iter().map(|s| s.0.max(0.0)).sum::<f32>().clamp(0.0, 1.0);
        // Very small fills still get a visible rounded cap.
        let end = if total > 0.0 { (total * bounds.width).max(h).min(bounds.width).round() } else { 0.0 };
        // Track only where there is no fill, so nothing peeks out behind it.
        if end < bounds.width - 0.5 {
            let rl = if end < 0.5 { r } else { 0.0 };
            frame.fill(
                &Path::rounded_rectangle(Point::new(end, 0.0), Size::new(bounds.width - end, h), corners(rl, r, r, rl)),
                track_color(theme),
            );
        }
        let mut x = 0.0f32;
        let n = self.segments.iter().filter(|s| s.0 > 0.0).count();
        let mut drawn = 0;
        for (frac, color) in &self.segments {
            if *frac <= 0.0 || x >= end {
                continue;
            }
            drawn += 1;
            let last = drawn == n;
            let w = if last { end - x } else { (frac * bounds.width).round().min(end - x) };
            if w < 0.5 {
                continue;
            }
            let rl = if x < 0.5 { r } else { 0.0 };
            let rr = if last || x + w >= end - 0.5 { if end >= bounds.width - 0.5 { r } else { 0.0 } } else { 0.0 };
            frame.fill(&Path::rounded_rectangle(Point::new(x, 0.0), Size::new(w, h), corners(rl, rr, rr, rl)), *color);
            x += w;
        }
        vec![frame.into_geometry()]
    }
}

// ---------------------------------------------------------------------------
// Per-core vertical meters
// ---------------------------------------------------------------------------

pub struct CoreMeters {
    pub values: Vec<f32>,
    pub color: Color,
    pub gap: f32,
    pub track: bool,
    /// Blend toward red as load rises (off for the all-white panel).
    pub heat: bool,
}

impl<M> canvas::Program<M, Theme, Renderer> for CoreMeters {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, theme: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry<Renderer>> {
        let mut frame = Frame::new(renderer, bounds.size());
        let n = self.values.len().max(1) as f32;
        let w = ((bounds.width - self.gap * (n - 1.0)) / n).max(1.0);
        let r = (w / 2.0).min(3.0);
        for (i, v) in self.values.iter().enumerate() {
            let x = i as f32 * (w + self.gap);
            let fill = gradient::Linear::new(Point::new(0.0, bounds.height), Point::new(0.0, 0.0))
                .add_stop(0.0, self.color)
                .add_stop(1.0, if self.heat { heat_shift(self.color, *v) } else { self.color });
            let frac = if *v > 0.005 { v.max(1.5 / bounds.height) } else { 0.0 };
            vmeter(&mut frame, x, w, bounds.height, frac, r, self.track.then(|| track_color(theme)), fill);
        }
        vec![frame.into_geometry()]
    }
}

/// Blend a base color toward warm as load increases.
fn heat_shift(base: Color, v: f32) -> Color {
    let hot = Color::from_rgb8(0xFF, 0x5C, 0x7A);
    let t = ((v - 0.5) * 2.0).clamp(0.0, 1.0);
    Color {
        r: base.r + (hot.r - base.r) * t,
        g: base.g + (hot.g - base.g) * t,
        b: base.b + (hot.b - base.b) * t,
        a: 1.0,
    }
}

// ---------------------------------------------------------------------------
// Panel sparkline: compact bar-history like iStat's menu bar graphs.
// ---------------------------------------------------------------------------

pub struct Spark {
    pub values: Vec<f32>,
    pub second: Option<Vec<f32>>,
    pub color: Color,
    pub second_color: Color,
    pub bars: usize,
    pub max: Option<f32>,
    /// Sub-sample scroll progress (0..=1); 1 = static.
    pub phase: f32,
}

impl<M> canvas::Program<M, Theme, Renderer> for Spark {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, theme: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry<Renderer>> {
        let mut frame = Frame::new(renderer, bounds.size());
        frame.fill(
            &Path::rounded_rectangle(Point::ORIGIN, bounds.size(), 3.0.into()),
            with_alpha(on_color(theme), 0.16),
        );
        let n = self.bars.max(2);
        let vals = &self.values;
        let max = self.max.unwrap_or_else(|| {
            let m = vals.iter().copied().fold(0.0, f32::max);
            let m2 = self.second.as_ref().map(|v| v.iter().copied().fold(0.0, f32::max)).unwrap_or(0.0);
            (m.max(m2) * 1.1).max(1024.0)
        });
        let inner = Rectangle { x: 1.5, y: 1.5, width: bounds.width - 3.0, height: bounds.height - 3.0 };
        let gap = 1.0;
        let bw = ((inner.width - gap * (n as f32 - 1.0)) / n as f32).max(1.0);
        // Scroll by a fraction of one bar; bars leaving/entering are clipped.
        let shift = (1.0 - self.phase.clamp(0.0, 1.0)) * (bw + gap);
        let x0 = inner.x;
        let x1 = inner.x + inner.width;
        let clip = |x: f32, w: f32| -> Option<(f32, f32)> {
            let a = x.max(x0);
            let b = (x + w).min(x1);
            (b - a > 0.2).then_some((a, b - a))
        };

        if let Some(v2) = &self.second {
            let mid = inner.y + inner.height / 2.0;
            let half = inner.height / 2.0;
            for (i, v) in vals.iter().enumerate() {
                let x = inner.x + (n as f32 - vals.len() as f32 + i as f32) * (bw + gap) + shift;
                let h = ((v / max).clamp(0.0, 1.0) * half).max(1.0);
                if let Some((x, w)) = clip(x, bw) {
                    frame.fill_rectangle(Point::new(x, mid - h), Size::new(w, h), self.color);
                }
            }
            for (i, v) in v2.iter().enumerate() {
                let x = inner.x + (n as f32 - v2.len() as f32 + i as f32) * (bw + gap) + shift;
                let h = ((v / max).clamp(0.0, 1.0) * half).max(1.0);
                if let Some((x, w)) = clip(x, bw) {
                    frame.fill_rectangle(Point::new(x, mid), Size::new(w, h), self.second_color);
                }
            }
        } else {
            for (i, v) in vals.iter().enumerate() {
                let x = inner.x + (n as f32 - vals.len() as f32 + i as f32) * (bw + gap) + shift;
                let frac = (v / max).clamp(0.0, 1.0);
                let h = (frac * inner.height).max(2.0);
                let Some((x, w)) = clip(x, bw) else { continue };
                let bw = w;
                let fill = gradient::Linear::new(Point::new(0.0, inner.y + inner.height), Point::new(0.0, inner.y))
                    .add_stop(0.0, with_alpha(self.color, 0.7))
                    .add_stop(1.0, self.color);
                frame.fill(&Path::rectangle(Point::new(x, inner.y + inner.height - h), Size::new(bw, h)), fill);
            }
        }
        vec![frame.into_geometry()]
    }
}

/// Tiny vertical level meter used in the panel.
pub struct Level {
    pub value: f32,
    pub color: Color,
}

impl<M> canvas::Program<M, Theme, Renderer> for Level {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, theme: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry<Renderer>> {
        let mut frame = Frame::new(renderer, bounds.size());
        let r = (bounds.width / 2.0).min(3.0);
        let frac = self.value.clamp(0.0, 1.0).max(2.0 / bounds.height);
        vmeter(&mut frame, 0.0, bounds.width, bounds.height, frac, r, Some(with_alpha(on_color(theme), 0.2)), self.color);
        vec![frame.into_geometry()]
    }
}

/// A small colored dot used in legends.
pub struct Dot(pub Color);

impl<M> canvas::Program<M, Theme, Renderer> for Dot {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry<Renderer>> {
        let mut frame = Frame::new(renderer, bounds.size());
        frame.fill(&Path::circle(frame.center(), bounds.width.min(bounds.height) / 2.0), self.0);
        vec![frame.into_geometry()]
    }
}

/// A rounded color swatch with an optional selection ring.
pub struct Swatch {
    pub color: Color,
    pub selected: bool,
}

impl<M> canvas::Program<M, Theme, Renderer> for Swatch {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, theme: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry<Renderer>> {
        let mut frame = Frame::new(renderer, bounds.size());
        let c = frame.center();
        let r = bounds.width.min(bounds.height) / 2.0;
        if self.selected {
            frame.stroke(&Path::circle(c, r - 1.0), Stroke::default().with_color(on_color(theme)).with_width(2.0));
            frame.fill(&Path::circle(c, r - 4.0), self.color);
        } else {
            frame.fill(&Path::circle(c, r - 2.0), self.color);
        }
        vec![frame.into_geometry()]
    }
}

/// A rounded strip split into equal color segments (palette preview).
pub struct PaletteStrip(pub Vec<Color>);

impl<M> canvas::Program<M, Theme, Renderer> for PaletteStrip {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry<Renderer>> {
        let mut frame = Frame::new(renderer, bounds.size());
        let n = self.0.len().max(1);
        let w = bounds.width / n as f32;
        let r = (bounds.height / 2.0).min(6.0);
        for (i, c) in self.0.iter().enumerate() {
            let first = i == 0;
            let last = i + 1 == n;
            let radius = cosmic::iced::border::Radius {
                top_left: if first { r } else { 0.0 },
                bottom_left: if first { r } else { 0.0 },
                top_right: if last { r } else { 0.0 },
                bottom_right: if last { r } else { 0.0 },
            };
            // +0.5 px overlap hides seams between segments.
            let extra = if last { 0.0 } else { 0.5 };
            frame.fill(&Path::rounded_rectangle(Point::new(i as f32 * w, 0.0), Size::new(w + extra, bounds.height), radius), *c);
        }
        vec![frame.into_geometry()]
    }
}
