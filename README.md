# Bettermon

A beautiful, highly customizable system monitor for the [COSMIC™](https://system76.com/cosmic) panel, inspired by iStat Menus.

Live graphs and values sit in your panel; clicking one opens a detailed dropdown for that component, with smooth scrolling history graphs, gauges, per-core meters, top apps and sensors.

<p align="center">
  <img src="docs/screenshots/panel.png" alt="Bettermon in the COSMIC panel: CPU and GPU graphs, memory level, network rates and temperatures" width="482">
</p>

<table>
  <tr>
    <td align="center"><img src="docs/screenshots/overview.png" alt="Overview dashboard" width="270"><br><sub><b>Overview</b> — every component at a glance</sub></td>
    <td align="center"><img src="docs/screenshots/cpu.png" alt="CPU tab" width="270"><br><sub><b>CPU</b> — user/system history, per-core meters, top apps</sub></td>
    <td align="center"><img src="docs/screenshots/gpu.png" alt="GPU tab" width="270"><br><sub><b>GPU</b> — utilization, VRAM, power and temperature gauges</sub></td>
  </tr>
  <tr>
    <td align="center"><img src="docs/screenshots/memory.png" alt="Memory tab" width="270"><br><sub><b>Memory</b> — pressure ring, cache vs. app memory, swap</sub></td>
    <td align="center"><img src="docs/screenshots/network.png" alt="Network tab" width="270"><br><sub><b>Network</b> — mirrored download/upload graph with peaks</sub></td>
    <td align="center"><img src="docs/screenshots/sensors.png" alt="Sensors tab" width="270"><br><sub><b>Sensors</b> — temperatures, fans and device batteries</sub></td>
  </tr>
</table>

### Make it yours

<p align="center">
  <img src="docs/screenshots/panel-styles.png" alt="Alternative panel styles: per-core bars, rings and the all-white mode" width="482"><br>
  <sub>Per-item styles (per-core bars, rings, text…) and the all-white panel mode</sub>
</p>

<table>
  <tr>
    <td align="center"><img src="docs/screenshots/settings-panel.png" alt="Panel settings with live preview" width="380"><br><sub>Reorder items and pick a style for each, with a live preview</sub></td>
    <td align="center"><img src="docs/screenshots/settings-appearance.png" alt="Appearance settings" width="380"><br><sub>Color themes and per-series colors</sub></td>
  </tr>
</table>

Screenshots are regenerated with `just screenshots` (personal details such as hostname, IP and MAC address are replaced automatically).

## Features

- **Panel items** for CPU, GPU, memory, network, disk, temperatures and battery. Reorder them, switch any off, and choose a style per item: graph, per-core bars, ring, level bar, text only or graph only. They can also be combined into a single button.
- **Detailed dropdown** with an Overview dashboard and tabs for every component:
  - history graphs over 1 minute to 1 hour, with hover tooltips
  - user/system CPU split and per-core meters, load averages and clocks
  - GPU utilization, VRAM, power, temperature and fan, plus VRAM used by each app (NVIDIA)
  - memory pressure ring (app memory vs. cache) and swap
  - network rates with peaks, interface details and totals
  - disk activity, volume usage, and disk I/O by app
  - temperatures, fans, and peripheral batteries (mice, keyboards…)
  - laptop battery: charge, time remaining, power draw, health and cycle count
- **Customization**: four color themes (or your COSMIC accent color), per-series colors, an all-white panel mode, text size, labels, update interval, °C/°F, bytes or bits, which network interface and which GPU to follow, and which app the "System Monitor" button opens.
- **Alerts**: desktop notifications for rules like "CPU usage above 90% for 30 s", "system disk free below 10%" or "battery level below 20%".
- **Light on resources**: about 1% of one CPU core while idle in the panel. Sampling runs on a background thread, and animations only run while the dropdown is open (unless you turn on panel animation).

## Hardware and OS support

Bettermon reads the kernel's own interfaces (`/proc`, `/sys`) where available, and falls back to the portable [`sysinfo`](https://crates.io/crates/sysinfo) crate elsewhere. Sections a machine can't provide are hidden instead of showing zeros.

| Area | Supported |
|---|---|
| CPU usage | Linux `/proc/stat` (user/system split); other OSes via sysinfo |
| CPU temperature | AMD `k10temp`/`zenpower`, Intel `coretemp`, ARM SoC sensors, and `/sys/class/thermal` zones as a fallback |
| GPU — NVIDIA | Proprietary driver through NVML. `nouveau` cards are listed with their hwmon sensors |
| GPU — AMD | `amdgpu`: utilization, VRAM, clocks, power, temperatures, fan |
| GPU — Intel | `i915` / `xe`: utilization derived from idle residency, clocks, and sensors where exposed |
| Several GPUs | Pick which one to follow in the GPU tab |
| Laptop battery | Energy- and charge-based batteries, multiple batteries, AC state |
| Disks | NVMe, SATA/SAS, virtio, MMC; btrfs subvolumes are shown once |
| OS | Developed on Linux. Without `/proc`, Bettermon uses sysinfo for CPU, memory, network, disk I/O and temperatures. GPU and battery details are Linux-only for now |

Tested on: CachyOS, Ryzen 7 5700X, GeForce RTX 4070 SUPER. AMD and Intel GPUs, laptop batteries and thermal-zone fallbacks are covered by a synthetic-hardware test (`src/fixture_tests.rs`). Reports from other machines are very welcome.

## Install

### Build dependencies

- Rust 1.93 or newer (`rustup` recommended)
- `pkg-config` and the `libxkbcommon` development headers
- optionally [`just`](https://github.com/casey/just)

| Distro | Command |
|---|---|
| Debian / Ubuntu / Pop!_OS | `sudo apt install cargo pkg-config libxkbcommon-dev just` |
| Fedora | `sudo dnf install cargo pkgconf-pkg-config libxkbcommon-devel just` |
| Arch / CachyOS / Manjaro | `sudo pacman -S rust pkgconf libxkbcommon just` |
| openSUSE | `sudo zypper install cargo pkg-config libxkbcommon-devel just` |

### Per-user install (no root)

```bash
./install.sh
```

Uninstall with `./install.sh --uninstall`.

### System-wide / packaging

```bash
just build-release
sudo just install            # or: just rootdir=/tmp/pkg install
```

Then open **Settings → Desktop → Panel → Applets** and add **Bettermon**.

### Optional runtime dependencies

- NVIDIA proprietary driver (provides `libnvidia-ml`) for NVIDIA GPU statistics
- `notify-send` (libnotify) for alert notifications
- a terminal (COSMIC Terminal, Alacritty, kitty, foot, …) to open terminal-based monitors like btop

## Configuration

Everything is configured from the gear tab in the dropdown. Settings are stored in `~/.config/bettermon/config.json`.

## Development

```bash
just test       # unit + synthetic-hardware tests
just dump       # print one sample of everything Bettermon reads
just gallery    # show the dropdown content in a normal window, cycling tabs
just screenshots   # regenerate docs/screenshots (needs ImageMagick)
cargo run --release -- --bench   # time the sampler
```

Environment variables for testing:

- `BETTERMON_ROOT=/path` reads `/sys` and `/usr/share` from a fixture tree.
- `BETTERMON_PORTABLE=1` forces the non-Linux (sysinfo) code paths.

Bettermon uses libcosmic's CPU renderer (tiny-skia). The wgpu renderer currently draws only the last canvas widget in transparent applet surfaces.

## License

Bettermon is free software, licensed under the [GNU General Public License v3.0](LICENSE) (`GPL-3.0-only`).
