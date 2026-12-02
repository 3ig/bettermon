//! Small helpers for reading kernel-provided files.
//!
//! All paths go through [`path`], which prefixes `BETTERMON_ROOT` when set.
//! Tests point that at fixture trees that mimic other machines (AMD/Intel
//! GPUs, laptops, ARM boards) so hardware we don't have can still be checked.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

fn root() -> &'static Option<PathBuf> {
    static ROOT: OnceLock<Option<PathBuf>> = OnceLock::new();
    ROOT.get_or_init(|| std::env::var_os("BETTERMON_ROOT").map(PathBuf::from))
}

/// Resolve an absolute system path (e.g. "/sys/class/drm").
pub fn path(p: impl AsRef<Path>) -> PathBuf {
    let p = p.as_ref();
    match root() {
        Some(r) => r.join(p.strip_prefix("/").unwrap_or(p)),
        None => p.to_path_buf(),
    }
}

pub fn read(p: impl AsRef<Path>) -> Option<String> {
    fs::read_to_string(p).ok().map(|s| s.trim().to_string())
}

pub fn num(p: impl AsRef<Path>) -> Option<i64> {
    read(p)?.parse().ok()
}

pub fn unum(p: impl AsRef<Path>) -> Option<u64> {
    read(p)?.parse().ok()
}

/// Entries of a directory, sorted, as full paths.
pub fn list(dir: impl AsRef<Path>) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(dir).map(|rd| rd.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    v.sort();
    v
}

/// First hwmon directory below `dir/hwmon`, if any.
pub fn hwmon_of(dir: &Path) -> Option<PathBuf> {
    list(dir.join("hwmon")).into_iter().find(|p| {
        p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("hwmon"))
    })
}

/// Look up a PCI device name in the system's pci.ids database.
/// Returns the marketing name when the entry has one in brackets
/// ("Navi 31 [Radeon RX 7900 XTX]" -> "Radeon RX 7900 XTX").
pub fn pci_name(vendor: u16, device: u16) -> Option<String> {
    static DB: OnceLock<Option<String>> = OnceLock::new();
    let db = DB.get_or_init(|| {
        ["/usr/share/hwdata/pci.ids", "/usr/share/misc/pci.ids", "/usr/share/pci.ids", "/usr/local/share/pciids/pci.ids"]
            .iter()
            .find_map(|p| fs::read_to_string(path(p)).ok())
    });
    let db = db.as_ref()?;
    let vhex = format!("{vendor:04x}");
    let dhex = format!("\t{device:04x}");
    let mut in_vendor = false;
    for line in db.lines() {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        if !line.starts_with('\t') {
            if in_vendor {
                return None;
            }
            in_vendor = line.starts_with(&vhex);
            continue;
        }
        if in_vendor && line.starts_with(&dhex) && !line.starts_with("\t\t") {
            let name = line[dhex.len()..].trim();
            if let (Some(a), Some(b)) = (name.find('['), name.rfind(']')) {
                if b > a + 1 {
                    return Some(name[a + 1..b].to_string());
                }
            }
            return Some(name.to_string());
        }
    }
    None
}
