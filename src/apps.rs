//! Finds installed system-monitor apps (desktop entries in the "Monitor"
//! category) and launches the one the user picked.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Clone)]
pub struct MonitorApp {
    /// Desktop file id without ".desktop", e.g. "com.system76.CosmicMonitor".
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
    exec: Vec<String>,
    terminal: bool,
}

fn data_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(h) = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).or_else(|| {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share"))
    }) {
        v.push(h.clone());
        v.push(h.join("flatpak/exports/share"));
    }
    let sys = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    v.extend(sys.split(':').filter(|s| !s.is_empty()).map(PathBuf::from));
    v.push(PathBuf::from("/var/lib/flatpak/exports/share"));
    v
}

/// Split an Exec= line into argv and drop desktop field codes (%U, %f, ...).
fn parse_exec(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => quoted = !quoted,
            '\\' if quoted => {
                if let Some(n) = chars.next() {
                    cur.push(n);
                }
            }
            c if c.is_whitespace() && !quoted => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out.retain(|a| !(a.len() == 2 && a.starts_with('%')));
    out
}

fn parse_entry(path: &Path) -> Option<MonitorApp> {
    let text = fs::read_to_string(path).ok()?;
    let mut in_main = false;
    let (mut name, mut exec, mut icon, mut cats) = (None, None, None, String::new());
    let (mut terminal, mut hidden) = (false, false);
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_main = line == "[Desktop Entry]";
            continue;
        }
        if !in_main {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        match k.trim() {
            "Name" => name = Some(v.trim().to_string()),
            "Exec" => exec = Some(v.trim().to_string()),
            "Icon" => icon = Some(v.trim().to_string()),
            "Categories" => cats = v.to_string(),
            "Terminal" => terminal = v.trim() == "true",
            "NoDisplay" | "Hidden" => hidden |= v.trim() == "true",
            _ => {}
        }
    }
    if hidden || !cats.split(';').any(|c| c == "Monitor") {
        return None;
    }
    let exec = parse_exec(&exec?);
    if exec.is_empty() {
        return None;
    }
    Some(MonitorApp {
        id: path.file_stem()?.to_string_lossy().to_string(),
        name: name?,
        icon,
        exec,
        terminal,
    })
}

/// All visible desktop entries in the Monitor category, COSMIC's first.
pub fn discover() -> Vec<MonitorApp> {
    let mut apps: Vec<MonitorApp> = Vec::new();
    for dir in data_dirs() {
        let Ok(rd) = fs::read_dir(dir.join("applications")) else { continue };
        let mut paths: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        paths.sort();
        for p in paths {
            if p.extension().is_some_and(|e| e == "desktop") {
                if let Some(app) = parse_entry(&p) {
                    // Earlier data dirs win (user overrides system).
                    if !apps.iter().any(|a| a.id == app.id) {
                        apps.push(app);
                    }
                }
            }
        }
    }
    apps.sort_by_key(|a| (a.id != "com.system76.CosmicMonitor", a.terminal, a.name.to_lowercase()));
    apps
}

fn on_path(bin: &str) -> bool {
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|d| d.join(bin).is_file()))
        .unwrap_or(false)
}

fn spawn(mut cmd: Command) -> bool {
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    match cmd.spawn() {
        Ok(mut child) => {
            // Reap it so it doesn't linger as a zombie.
            std::thread::spawn(move || child.wait());
            true
        }
        Err(_) => false,
    }
}

impl MonitorApp {
    pub fn launch(&self) -> bool {
        if self.terminal {
            for term in ["cosmic-term", "alacritty", "kitty", "foot", "gnome-terminal", "konsole", "xterm"] {
                if on_path(term) {
                    let mut c = Command::new(term);
                    c.arg(if term == "gnome-terminal" { "--" } else { "-e" }).args(&self.exec);
                    return spawn(c);
                }
            }
            return false;
        }
        let mut c = Command::new(&self.exec[0]);
        c.args(&self.exec[1..]);
        spawn(c)
    }
}

/// Run a user-supplied command line through the shell.
pub fn launch_command(cmdline: &str) -> bool {
    let cmdline = cmdline.trim();
    if cmdline.is_empty() {
        return false;
    }
    let mut c = Command::new("sh");
    c.arg("-c").arg(cmdline);
    spawn(c)
}
