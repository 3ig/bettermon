//! Color palettes and per-role color resolution.

use cosmic::iced::Color;

use crate::config::{Config, Palette, Role};

pub const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a: 1.0 }
}

/// Colors the user can pick for any role.
pub const SWATCHES: [Color; 14] = [
    rgb(0x4D, 0x9F, 0xFF), // blue
    rgb(0x22, 0xD3, 0xEE), // cyan
    rgb(0x2D, 0xD4, 0xBF), // teal
    rgb(0x34, 0xD3, 0x99), // green
    rgb(0xA3, 0xE6, 0x35), // lime
    rgb(0xFB, 0xBF, 0x24), // amber
    rgb(0xFB, 0x92, 0x3C), // orange
    rgb(0xF8, 0x71, 0x71), // red
    rgb(0xFF, 0x5C, 0x7A), // rose
    rgb(0xF4, 0x72, 0xB6), // pink
    rgb(0xB0, 0x7C, 0xFF), // purple
    rgb(0x81, 0x8C, 0xF8), // indigo
    rgb(0x94, 0xA3, 0xB8), // slate
    rgb(0xE5, 0xE7, 0xEB), // silver
];

fn preset(p: Palette, r: Role) -> Color {
    use Role::*;
    match p {
        Palette::Vivid => match r {
            CpuUser => rgb(0x4D, 0x9F, 0xFF),
            CpuSystem => rgb(0xFF, 0x5C, 0x7A),
            Gpu => rgb(0xB0, 0x7C, 0xFF),
            GpuMemory => rgb(0xF4, 0x72, 0xB6),
            MemApp => rgb(0x34, 0xD3, 0x99),
            MemCache => rgb(0xFB, 0xBF, 0x24),
            NetDown => rgb(0x22, 0xD3, 0xEE),
            NetUp => rgb(0xFB, 0x92, 0x3C),
            DiskRead => rgb(0x81, 0x8C, 0xF8),
            DiskWrite => rgb(0xF8, 0x71, 0x71),
        },
        Palette::Pastel => match r {
            CpuUser => rgb(0x93, 0xC5, 0xFD),
            CpuSystem => rgb(0xFD, 0xA4, 0xAF),
            Gpu => rgb(0xC4, 0xB5, 0xFD),
            GpuMemory => rgb(0xF9, 0xA8, 0xD4),
            MemApp => rgb(0x86, 0xEF, 0xAC),
            MemCache => rgb(0xFD, 0xE6, 0x8A),
            NetDown => rgb(0x67, 0xE8, 0xF9),
            NetUp => rgb(0xFD, 0xBA, 0x74),
            DiskRead => rgb(0xA5, 0xB4, 0xFC),
            DiskWrite => rgb(0xFC, 0xA5, 0xA5),
        },
        Palette::Neon => match r {
            CpuUser => rgb(0x00, 0xD1, 0xFF),
            CpuSystem => rgb(0xFF, 0x2D, 0x95),
            Gpu => rgb(0xBF, 0x5A, 0xF2),
            GpuMemory => rgb(0xFF, 0x66, 0xC4),
            MemApp => rgb(0x30, 0xF2, 0x8C),
            MemCache => rgb(0xFF, 0xE1, 0x4D),
            NetDown => rgb(0x00, 0xF0, 0xFF),
            NetUp => rgb(0xFF, 0x9F, 0x1C),
            DiskRead => rgb(0x7C, 0x83, 0xFF),
            DiskWrite => rgb(0xFF, 0x4D, 0x4D),
        },
        Palette::Accent => unreachable!(),
    }
}

/// Resolved colors for one frame.
#[derive(Clone, Copy)]
pub struct Colors {
    accent: Color,
    on: Color,
}

impl Colors {
    pub fn new(accent: Color, on: Color) -> Self {
        Self { accent, on }
    }

    pub fn get(&self, cfg: &Config, r: Role) -> Color {
        if let Some(i) = cfg.color_override(r) {
            return SWATCHES.get(i).copied().unwrap_or(self.accent);
        }
        self.default_for(cfg.palette, r)
    }

    pub fn default_for(&self, p: Palette, r: Role) -> Color {
        if p == Palette::Accent {
            use Role::*;
            return match r {
                CpuUser | Gpu | MemApp | NetDown | DiskRead => self.accent,
                _ => Color { a: 0.55, ..self.on },
            };
        }
        preset(p, r)
    }
}

pub fn temp_color(t: f32) -> Color {
    match t {
        t if t < 50.0 => rgb(0x34, 0xD3, 0x99),
        t if t < 70.0 => rgb(0xFB, 0xBF, 0x24),
        t if t < 85.0 => rgb(0xFB, 0x92, 0x3C),
        _ => rgb(0xF8, 0x71, 0x71),
    }
}

pub fn load_color(v: f32) -> Color {
    match v {
        v if v < 0.6 => rgb(0x34, 0xD3, 0x99),
        v if v < 0.85 => rgb(0xFB, 0xBF, 0x24),
        _ => rgb(0xF8, 0x71, 0x71),
    }
}
