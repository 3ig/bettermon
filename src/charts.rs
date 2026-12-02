//! Canvas-drawn visuals: area graphs with gradient fills, mirrored network
//! graphs, ring gauges, stacked bars and per-core meters.

use cosmic::iced::mouse;
use cosmic::iced::widget::canvas::{self, Frame, Geometry, LineCap, Path, Stroke, gradient};
use cosmic::iced::{Color, Point, Radians, Rectangle, Size};
use cosmic::{Renderer, Theme};

use crate::history::History;

pub fn with_alpha(c: Color, a: f32) -> Color {
    Color { a, ..c }
}

fn grid_color(theme: &Theme) -> Color {
    let on: Color = theme.cosmic().background(false).on.into();
    with_alpha(on, 0.07)
}

fn track_color(theme: &Theme) -> Color {
    let on: Color = theme.cosmic().background(false).on.into();
    with_alpha(on, 0.10)
}

/// Build a smooth-ish polyline through the samples (right-aligned: newest at
/// the right edge).
fn series_points(values: &[f32], capacity: usize, max: f32, bounds: Size, pad_top: f32) -> Vec<Point> {
    let n = capacity.max(2);
    let step = bounds.width / (n - 1) as f32;
    let start = n.saturating_sub(values.len());
    let h = bounds.height - pad_top;
    values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let x = (start + i) as f32 * step;
            let y = bounds.height - (v / max).clamp(0.0, 1.0) * h;
            Point::new(x, y)
        })
        .collect()
}

fn area_path(points: &[Point], baseline: f32) -> Path {
    Path::new(|b| {
        if let Some(first) = points.first() {
            b.move_to(Point::new(first.x, baseline));
            for p in points {
                b.line_to(*p);
            }
            b.line_to(Point::new(points.last().unwrap().x, baseline));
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

fn draw_gradient_area(frame: &mut Frame<Renderer>, pts: &[Point], color: Color, top: f32, bottom: f32, line: f32) {
    if pts.len() < 2 {
        return;
    }
    let fill = gradient::Linear::new(Point::new(0.0, top), Point::new(0.0, bottom))
        .add_stop(0.0, with_alpha(color, 0.45))
        .add_stop(1.0, with_alpha(color, 0.03));
    frame.fill(&area_path(pts, bottom), fill);
    if line > 0.0 {
        frame.stroke(
            &line_path(pts),
            Stroke::default()
                .with_color(color)
                .with_width(line)
                .with_line_cap(LineCap::Round),
        );
    }
}

// ---------------------------------------------------------------------------
// Area graph (one or more series, optionally stacked)
// ---------------------------------------------------------------------------

pub struct AreaGraph<'a> {
    pub series: Vec<(&'a History, Color)>,
    pub stacked: bool,
    /// Fixed maximum, or `None` to autoscale.
    pub max: Option<f32>,
    pub grid: bool,
    pub line: f32,
}

impl<'a, M> canvas::Program<M, Theme, Renderer> for AreaGraph<'a> {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, theme: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry<Renderer>> {
        let mut frame = Frame::new(renderer, bounds.size());
        let size = bounds.size();

        if self.grid {
            let g = grid_color(theme);
            for i in 1..4 {
                let y = (size.height * i as f32 / 4.0).round() + 0.5;
                frame.stroke(
                    &Path::line(Point::new(0.0, y), Point::new(size.width, y)),
                    Stroke::default().with_color(g).with_width(1.0),
                );
            }
        }

        let capacity = self.series.first().map(|(h, _)| h.capacity()).unwrap_or(60);
        let max = self.max.unwrap_or_else(|| {
            let m = if self.stacked {
                let len = self.series.iter().map(|(h, _)| h.len()).max().unwrap_or(0);
                (0..len)
                    .map(|i| self.series.iter().map(|(h, _)| h.get(i)).sum::<f32>())
                    .fold(0.0, f32::max)
            } else {
                self.series.iter().map(|(h, _)| h.max()).fold(0.0, f32::max)
            };
            (m * 1.15).max(1e-6)
        });

        if self.stacked {
            // Draw from the top of the stack down so lower layers sit in front.
            let mut acc: Vec<Vec<f32>> = Vec::new();
            let mut running: Vec<f32> = Vec::new();
            for (h, _) in &self.series {
                let v = h.values();
                if running.len() < v.len() {
                    running.resize(v.len(), 0.0);
                }
                for (i, x) in v.iter().enumerate() {
                    running[i] += x;
                }
                acc.push(running.clone());
            }
            for (i, (_, color)) in self.series.iter().enumerate().rev() {
                let pts = series_points(&acc[i], capacity, max, size, 2.0);
                draw_gradient_area(&mut frame, &pts, *color, 0.0, size.height, self.line);
            }
        } else {
            for (h, color) in &self.series {
                let pts = series_points(&h.values(), capacity, max, size, 2.0);
                draw_gradient_area(&mut frame, &pts, *color, 0.0, size.height, self.line);
            }
        }

        vec![frame.into_geometry()]
    }
}

// ---------------------------------------------------------------------------
// Mirrored graph: one series above the midline, the other below.
// ---------------------------------------------------------------------------

pub struct MirrorGraph<'a> {
    pub up: (&'a History, Color),
    pub down: (&'a History, Color),
    pub line: f32,
}

impl<'a, M> canvas::Program<M, Theme, Renderer> for MirrorGraph<'a> {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, theme: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry<Renderer>> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let mid = (bounds.height / 2.0).round();
        let half = Size::new(w, mid - 1.0);
        let cap = self.up.0.capacity();
        // Share one scale so the two directions are visually comparable.
        let max = (self.up.0.max().max(self.down.0.max()) * 1.15).max(1024.0);

        let up_pts = series_points(&self.up.0.values(), cap, max, half, 1.0);
        draw_gradient_area(&mut frame, &up_pts, self.up.1, 0.0, half.height, self.line);

        let down_pts: Vec<Point> = series_points(&self.down.0.values(), cap, max, half, 1.0)
            .into_iter()
            .map(|p| Point::new(p.x, bounds.height - p.y))
            .collect();
        if down_pts.len() >= 2 {
            let fill = gradient::Linear::new(Point::new(0.0, bounds.height), Point::new(0.0, mid + 1.0))
                .add_stop(0.0, with_alpha(self.down.1, 0.45))
                .add_stop(1.0, with_alpha(self.down.1, 0.03));
            frame.fill(&area_path(&down_pts, bounds.height - half.height), fill);
            frame.stroke(
                &line_path(&down_pts),
                Stroke::default().with_color(self.down.1).with_width(self.line).with_line_cap(LineCap::Round),
            );
        }

        frame.stroke(
            &Path::line(Point::new(0.0, mid + 0.5), Point::new(w, mid + 0.5)),
            Stroke::default().with_color(grid_color(theme)).with_width(1.0),
        );
        vec![frame.into_geometry()]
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
        let r = bounds.width.min(bounds.height) / 2.0 - self.thickness / 2.0 - 1.0;
        frame.stroke(
            &Path::circle(c, r),
            Stroke::default().with_color(track_color(theme)).with_width(self.thickness),
        );
        let start0 = -std::f32::consts::FRAC_PI_2;
        let mut acc = 0.0f32;
        let total: f32 = self.segments.iter().map(|s| s.0).sum();
        for (i, (frac, color)) in self.segments.iter().enumerate() {
            let frac = frac.clamp(0.0, 1.0 - acc);
            if frac <= 0.002 {
                continue;
            }
            let a0 = start0 + acc * std::f32::consts::TAU;
            let a1 = start0 + (acc + frac) * std::f32::consts::TAU;
            let path = Path::new(|b| {
                b.arc(canvas::path::Arc {
                    center: c,
                    radius: r,
                    start_angle: Radians(a0),
                    end_angle: Radians(a1),
                })
            });
            // Round only the outermost cap so stacked segments butt cleanly.
            let last = i == self.segments.len() - 1 || acc + frac >= total - 0.001;
            frame.stroke(
                &path,
                Stroke::default()
                    .with_color(*color)
                    .with_width(self.thickness)
                    .with_line_cap(if last { LineCap::Round } else { LineCap::Butt }),
            );
            acc += frac;
        }
        vec![frame.into_geometry()]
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
        let radius = h / 2.0;
        frame.fill(
            &Path::rounded_rectangle(Point::ORIGIN, bounds.size(), radius.into()),
            track_color(theme),
        );
        // Clip-like effect: draw the whole filled extent as one rounded rect
        // in the first color, then overlay later segments.
        let total: f32 = self.segments.iter().map(|s| s.0).sum::<f32>().clamp(0.0, 1.0);
        if total <= 0.0 {
            return vec![frame.into_geometry()];
        }
        let mut x = 0.0;
        let n = self.segments.len();
        for (i, (frac, color)) in self.segments.iter().enumerate() {
            let w = (frac.clamp(0.0, 1.0) * bounds.width).max(0.0);
            if w < 0.5 {
                continue;
            }
            let is_first = x == 0.0;
            let is_last = i == n - 1 || (x + w) >= total * bounds.width - 0.5;
            let r = cosmic::iced::border::Radius {
                top_left: if is_first { radius } else { 0.0 },
                bottom_left: if is_first { radius } else { 0.0 },
                top_right: if is_last { radius } else { 0.0 },
                bottom_right: if is_last { radius } else { 0.0 },
            };
            let w_draw = if is_first { w.max(h) } else { w };
            frame.fill(
                &Path::rounded_rectangle(Point::new(x, 0.0), Size::new(w_draw, h), r),
                *color,
            );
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
}

impl<M> canvas::Program<M, Theme, Renderer> for CoreMeters {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, theme: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry<Renderer>> {
        let mut frame = Frame::new(renderer, bounds.size());
        let n = self.values.len().max(1) as f32;
        let gap = 4.0;
        let w = ((bounds.width - gap * (n - 1.0)) / n).max(2.0);
        let r = (w / 2.0).min(3.0);
        for (i, v) in self.values.iter().enumerate() {
            let x = i as f32 * (w + gap);
            frame.fill(
                &Path::rounded_rectangle(Point::new(x, 0.0), Size::new(w, bounds.height), r.into()),
                track_color(theme),
            );
            let h = (v.clamp(0.0, 1.0) * bounds.height).max(if *v > 0.005 { 2.0 } else { 0.0 });
            if h > 0.0 {
                let fill = gradient::Linear::new(Point::new(0.0, bounds.height), Point::new(0.0, 0.0))
                    .add_stop(0.0, self.color)
                    .add_stop(1.0, heat_shift(self.color, *v));
                frame.fill(
                    &Path::rounded_rectangle(Point::new(x, bounds.height - h), Size::new(w, h), r.into()),
                    fill,
                );
            }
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

pub struct Spark<'a> {
    pub history: &'a History,
    pub second: Option<&'a History>,
    pub color: Color,
    pub second_color: Color,
    pub bars: usize,
    pub max: Option<f32>,
}

impl<'a, M> canvas::Program<M, Theme, Renderer> for Spark<'a> {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, theme: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry<Renderer>> {
        let mut frame = Frame::new(renderer, bounds.size());
        // Background capsule.
        frame.fill(
            &Path::rounded_rectangle(Point::ORIGIN, bounds.size(), 3.0.into()),
            with_alpha(theme.cosmic().background(false).on.into(), 0.08),
        );
        let n = self.bars.max(2);
        let vals = self.history.last_n(n);
        let vals2 = self.second.map(|h| h.last_n(n));
        let max = self.max.unwrap_or_else(|| {
            let m = vals.iter().copied().fold(0.0, f32::max);
            let m2 = vals2.as_ref().map(|v| v.iter().copied().fold(0.0, f32::max)).unwrap_or(0.0);
            (m.max(m2) * 1.1).max(1024.0)
        });
        let inner = Rectangle {
            x: 1.5,
            y: 1.5,
            width: bounds.width - 3.0,
            height: bounds.height - 3.0,
        };
        let gap = 1.0;
        let bw = ((inner.width - gap * (n as f32 - 1.0)) / n as f32).max(1.0);
        let offset = n - vals.len();

        if let Some(v2) = &vals2 {
            // Two half-height mirrored series (network / disk).
            let mid = inner.y + inner.height / 2.0;
            let half = inner.height / 2.0;
            for (i, v) in vals.iter().enumerate() {
                let x = inner.x + (offset + i) as f32 * (bw + gap);
                let h = ((v / max).clamp(0.0, 1.0) * half).max(0.6);
                frame.fill_rectangle(Point::new(x, mid - h), Size::new(bw, h), self.color);
            }
            for (i, v) in v2.iter().enumerate() {
                let x = inner.x + (n - v2.len() + i) as f32 * (bw + gap);
                let h = ((v / max).clamp(0.0, 1.0) * half).max(0.6);
                frame.fill_rectangle(Point::new(x, mid), Size::new(bw, h), self.second_color);
            }
        } else {
            for (i, v) in vals.iter().enumerate() {
                let x = inner.x + (offset + i) as f32 * (bw + gap);
                let frac = (v / max).clamp(0.0, 1.0);
                let h = (frac * inner.height).max(0.8);
                let fill = gradient::Linear::new(
                    Point::new(0.0, inner.y + inner.height),
                    Point::new(0.0, inner.y),
                )
                .add_stop(0.0, with_alpha(self.color, 0.75))
                .add_stop(1.0, self.color);
                frame.fill(
                    &Path::rectangle(Point::new(x, inner.y + inner.height - h), Size::new(bw, h)),
                    fill,
                );
            }
        }
        vec![frame.into_geometry()]
    }
}

/// Tiny vertical level meter used in the panel (memory, VRAM, temps).
pub struct Level {
    pub value: f32,
    pub color: Color,
}

impl<M> canvas::Program<M, Theme, Renderer> for Level {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, theme: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry<Renderer>> {
        let mut frame = Frame::new(renderer, bounds.size());
        let r = (bounds.width / 2.0).min(3.0);
        frame.fill(
            &Path::rounded_rectangle(Point::ORIGIN, bounds.size(), r.into()),
            with_alpha(theme.cosmic().background(false).on.into(), 0.12),
        );
        let h = (self.value.clamp(0.0, 1.0) * bounds.height).max(1.0);
        frame.fill(
            &Path::rounded_rectangle(Point::new(0.0, bounds.height - h), Size::new(bounds.width, h), r.into()),
            self.color,
        );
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
