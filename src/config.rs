//! Tiny key=value config at ~/.config/bettermon/config.

use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelStyle {
    /// Mini graph + value.
    Graph,
    /// Value only, compact.
    Text,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub show_cpu: bool,
    pub show_gpu: bool,
    pub show_mem: bool,
    pub show_net: bool,
    pub show_disk: bool,
    pub show_temp: bool,
    pub style: PanelStyle,
    pub interval_ms: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            show_cpu: true,
            show_gpu: true,
            show_mem: true,
            show_net: true,
            show_disk: false,
            show_temp: true,
            style: PanelStyle::Graph,
            interval_ms: 1000,
        }
    }
}

fn path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("bettermon").join("config"))
}

impl Config {
    pub fn load() -> Self {
        let mut c = Self::default();
        let Some(p) = path() else { return c };
        let Ok(s) = fs::read_to_string(p) else { return c };
        for line in s.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            let b = v == "true";
            match k {
                "cpu" => c.show_cpu = b,
                "gpu" => c.show_gpu = b,
                "mem" => c.show_mem = b,
                "net" => c.show_net = b,
                "disk" => c.show_disk = b,
                "temp" => c.show_temp = b,
                "style" => c.style = if v == "text" { PanelStyle::Text } else { PanelStyle::Graph },
                "interval_ms" => c.interval_ms = v.parse().unwrap_or(1000).clamp(250, 10_000),
                _ => {}
            }
        }
        c
    }

    pub fn save(&self) {
        let Some(p) = path() else { return };
        if let Some(dir) = p.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let s = format!(
            "cpu={}\ngpu={}\nmem={}\nnet={}\ndisk={}\ntemp={}\nstyle={}\ninterval_ms={}\n",
            self.show_cpu,
            self.show_gpu,
            self.show_mem,
            self.show_net,
            self.show_disk,
            self.show_temp,
            if self.style == PanelStyle::Text { "text" } else { "graph" },
            self.interval_ms
        );
        let _ = fs::write(p, s);
    }
}
