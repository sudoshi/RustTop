<p align="center">
  <img src="assets/icons/rt-icon-tahoe.png" width="160" height="160" alt="RustTop icon">
</p>

<h1 align="center">RustTop</h1>

<p align="center">
  <strong>A fast, polished, cross-platform system monitor built with Rust and iced.</strong>
</p>

<p align="center">
  <a href="https://github.com/sudoshi/RustTop/releases">Downloads</a> &bull;
  <a href="#live-dashboard">Live dashboard</a> &bull;
  <a href="#features">Classic</a> &bull;
  <a href="#installation">Installation</a> &bull;
  <a href="#building-from-source">Build</a> &bull;
  <a href="#configuration">Configuration</a> &bull;
  <a href="#architecture">Architecture</a> &bull;
  <a href="docs/api.md">API</a> &bull;
  <a href="ROADMAP.md">Roadmap</a>
</p>

![RustTop 0.4.0 live dashboard showing CPU threads, load gauges, network traffic, processes, temperatures and storage](assets/screenshot.png)

## Overview

RustTop is a desktop system monitor for Linux, macOS, and Windows. It pairs a GPU-accelerated `iced` interface with Rust-native collectors for CPU, memory, disk, network, process, GPU, battery, and sensor data.

The macOS app opens the live dashboard at 1,623 × 860 points on first launch, excluding the title bar. It remembers later resizes. CPU threads are on the left, CPU, RAM and GPU gauges sit above network activity in the middle, and processes, thermals and storage are on the right. Resize the window to scale text and charts together. Extra vertical space adds process rows. The gaps between panels are 20% transparent by default.

Use `--dashboard` to open this view on other platforms or `--classic` for the original configurable interface on macOS. Linux and Windows still open Classic by default.

### Live dashboard

The default polling interval is **500 ms**. Pass `--interval 1000` for one second. On macOS, per-process traffic refreshes about every two seconds. CPU frequency, additional temperature sensors and storage capacity refresh about every five seconds. A dash marks an unavailable reading or an average with insufficient history.

CPU thread bars and all three gauges use the displayed percentage. Green covers values below 33%, yellow starts at 33%, and red starts at 67%. The colors blend when a reading changes bands. Press `A` to toggle animation or launch with `--reduce-motion`.

| Control | Action |
|---|---|
| `M` or `--mini` | Switch to Mini. Press `M` again to restore the full window size. |
| `F` | Float the dashboard above other windows or pin Mini. |
| `E` | Rearrange panels and gauges by dragging them. Drag the divider to resize the CPU column. |
| `T` | Toggle transparent gaps. |
| `1` through `4` | Inspect CPU, RAM, GPU or network details. |
| `/` | Filter processes by name or PID. Click a column to sort, scroll to browse, or click a row to follow that process. |
| `Space` | Pause or resume recording. |
| `R` | Show the recorder and select a 5, 15 or 60 minute window. |
| Hover or click a chart | Preview a moment or hold it for inspection. |
| `←` and `→` | Step through recorded samples. |
| `[` and `]` | Jump between recorded events. |
| `L` | Return to live readings. |

The recorder keeps samples in memory for the current session. It starts with a 15 minute window and keeps the full process list for 90 seconds. Older samples keep up to 64 processes, prioritizing the selected process and the busiest ones. Layout, window size, recorder duration, transparency and motion settings are saved beside the configuration file in `config.dashboard.json`.

## Current Release

Version `v0.4.0` introduces the resizable live dashboard with half-second polling, process history, a flight recorder and Mini mode. The Classic interface remains available on every platform.

Choose a package for your platform on the [GitHub Releases page](https://github.com/sudoshi/RustTop/releases).

| Platform | Installer |
|---|---|
| Debian or Ubuntu x86_64 with glibc 2.39 or later | `.deb` |
| macOS on Intel or Apple Silicon | Signed and notarized `.dmg` |
| Windows x64 | `.msi` |

## Features

The Classic interface supports configurable panels and process controls.

<details>
<summary>View the Classic interface</summary>

![RustTop Classic](assets/screenshot-classic.png)

</details>

- **System Load Gauges** - CPU, GPU, and system memory are shown side by side at the top of the app as radial gauges with live percentages and warning bands.
- **CPU** - Utilization history plus a btop-style per-core panel with usage bars, activity dots, and average/peak readings.
- **Memory** - Memory history graph beside the CPU panel, with percentage and amount used in the panel header.
- **GPU** - Linux AMD discovery via sysfs, NVIDIA discovery through NVML, Intel Linux detection baselines, and macOS IOKit support. The panel shows VRAM, temperature, clock, power, fan RPM where available, and utilization history.
- **Storage** - Each mounted disk has a donut gauge showing percentage used, plus mount point, filesystem, used/total space, free space, and read/write throughput.
- **Network** - Download and upload rates with compact sparklines.
- **Battery** - Battery status is represented in the header as a compact battery-shaped indicator with the percentage inside it when battery data is available.
- **Sensors** - Thermal readings from `sysinfo::Components` are available in the right-side Sensors view.
- **Processes** - Sortable process table with filter input, match highlighting, saved filters, tree/detail modes, configurable signal actions, keyboard navigation, persisted column presets, and virtualized scrolling for large hosts.
- **Processes/Sensors Toggle** - The right rail can switch between the process table and sensors, keeping the primary dashboard dense without hiding disk or network panels.
- **Panel Controls** - Contract, maximize, or dock individual panels; the remaining panels reflow to fill the space, and docked panels keep live readings in a dock bar.
- **Glass Appearance** - Charcoal glass surfaces with selectable themes, a transparency toggle, and adjustable opacity.
- **Settings + Layouts** - In-app Customize strip (`,`) for layout presets, column split, theme, transparency, opacity, compact mode, and alerts.
- **History, Alerts, and Exports** - Persistent JSONL history, sustained-threshold alert evaluation, JSON/CSV snapshots, and incident bundle export for scripts, reports, and troubleshooting.
- **Optional Local API** - Default-off HTTP API with versioned JSON snapshots, active alerts, health checks, and Prometheus text metrics. Loopback is the safe default; non-loopback binds require a bearer token.
- **Adaptive Desktop Layout** - Panels use proportional sizing, rounded containers, and a compact 1200x800 default window with an 800x500 minimum. Column split (50/50, 65/35, 35/65) and window size are remembered between sessions.
- **Keyboard Workflow** - Common process and layout operations are available without leaving the keyboard.

## Installation

Download the installer for your system from [GitHub Releases](https://github.com/sudoshi/RustTop/releases). Check the SHA-256 hash against the release notes before installing.

### Debian and Ubuntu

From the directory containing the downloaded package, run the following commands. You can also launch RustTop from your desktop application menu.

```bash
sudo apt install ./rust-top_0.4.0-1_amd64.deb
rust_top
```

### macOS

Open the DMG, drag `RustTop.app` into Applications and eject the disk image. The same installer works on Intel and Apple Silicon.

### Windows

Open the x64 MSI and approve installation to Program Files. Launch RustTop from the Start menu. You can remove it in **Settings → Apps → Installed apps**. The 0.4.0 Windows installer is unsigned.

### From Source

The crate is not published to crates.io yet. Until then, install from GitHub Releases or build from source.

## Building From Source

### Prerequisites

Rust toolchain:

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Ubuntu/Debian system dependencies:

```bash
sudo apt install -y build-essential pkg-config libfontconfig1-dev \
    libxkbcommon-dev libwayland-dev libvulkan-dev
```

macOS requires Xcode Command Line Tools and Rust. Windows release builds use the MSVC Rust target.

### Build And Run

```bash
git clone https://github.com/sudoshi/RustTop.git
cd RustTop
cargo build --release --locked
./target/release/rust_top
```

### Build A Debian Package

```bash
cargo install cargo-deb
cargo build --release --locked
cargo deb --no-build
sudo apt install ./target/debian/rust-top_*.deb
```

### Build A macOS App Bundle

```bash
./scripts/build-macos-app.sh

# Or install to /Applications
./scripts/build-macos-app.sh --install
```

## CLI Usage

RustTop can run as a GUI, a one-shot exporter, or a headless API process.

```bash
# GUI
rust_top

# Custom config and refresh interval
rust_top --config ./rusttop.toml --interval 500

# Disable GPU collection
rust_top --no-gpu

# Export one snapshot and exit
rust_top --export-json snapshot.json
rust_top --export-csv snapshot.csv
rust_top --export-json snapshot.json --export-csv snapshot.csv

# Append one JSONL history sample and exit
rust_top --record-history

# Write an incident bundle directory and exit
rust_top --incident-bundle rusttop-incident

# Start the local API
rust_top --api --api-addr 127.0.0.1:9977 --api-token local-dev-token
curl -H "Authorization: Bearer local-dev-token" http://127.0.0.1:9977/api/v1/snapshot
curl -H "Authorization: Bearer local-dev-token" http://127.0.0.1:9977/metrics
```

## Classic Keyboard Shortcuts

| Shortcut | Action |
|----------|--------|
| `q` | Quit |
| `,` | Toggle the Customize strip |
| `/` | Focus process filter |
| `Esc` | Clear filter/selection |
| `Up` / `Down` | Select process |
| `Del` / `k` | Confirm then send selected signal |
| `s` | Cycle process signal action |
| `Enter` | Toggle process details |
| `t` | Toggle process tree mode |
| `f` / `w` | Cycle or save process filters |
| `c` | Cycle process column preset |
| `l` | Cycle layout preset |
| `m` | Toggle compact mode |
| `g` | Cycle theme |
| `[` / `]` | Decrease or increase window opacity |
| `{` / `}` | Cycle column split ratio |
| `0` | Restore all contracted or docked panels |
| `F1` - `F5` | Sort process table |
| `Tab` | Reverse process sort direction |

## Configuration

RustTop creates a TOML config automatically when needed. You can also provide one explicitly:

```bash
rust_top --config ./rusttop.toml
```

Representative config:

```toml
[refresh]
interval_ms = 500

[appearance]
theme = "tokyo-night"
layout_preset = "balanced"
compact_mode = false
transparent_background = false
window_opacity = 0.78        # 0.25 to 1.0
split_ratio = "balanced"     # balanced, left-wide, right-wide
contracted_panels = []
docked_panels = []           # e.g. ["gpu", "network"]

[panels]
cpu = true
memory = true
gpu = true
network = true
disk = true
battery = true
sensors = true
processes = true

[window]
width = 1200
height = 800
min_width = 800
min_height = 500

[process_table]
default_sort = "cpu"
sort_ascending = false
columns = ["pid", "name", "cpu", "memory", "status"]
saved_filters = []

[history]
enabled = false
interval_seconds = 60
retention_samples = 1440

[alerts]
enabled = true
desktop_notifications = false
min_duration_seconds = 10
cpu_percent = 90.0
memory_percent = 90.0
swap_percent = 50.0
disk_used_percent = 90.0
sensor_warm_c = 75.0
sensor_critical_c = 90.0
gpu_temperature_c = 85.0
gpu_vram_percent = 90.0
battery_low_percent = 15.0
battery_health_percent = 70.0

[api]
enabled = false
address = "127.0.0.1:9977"
# token = "replace-me"
```

Layout presets:

- `balanced` - default dashboard with CPU, GPU, network, memory, disks, and right-side process/sensor views.
- `focus-processes` - keeps CPU, memory, network, and process inspection prominent.
- `minimal` - trims the interface to core CPU, memory, and network monitoring.

## Architecture

```text
src/
├── api.rs                     # Default-off local HTTP API and Prometheus endpoint
├── alerts.rs                  # Sustained-threshold alert engine
├── config.rs                  # TOML config, CLI, runtime options
├── export.rs                  # JSON/CSV snapshots, JSONL history, incident bundles
├── main.rs                    # Entry point, window config, icon, mode selection
├── metrics/                   # Data collection with no GUI dependencies
│   ├── battery.rs             # Battery capacity/health/status
│   ├── collector.rs           # SystemMetrics orchestration
│   ├── cpu.rs                 # CPU totals, per-core usage, history
│   ├── disk.rs                # Mount points, capacity, disk I/O rates
│   ├── gpu.rs                 # AMD/NVIDIA/Intel/macOS GPU telemetry
│   ├── history.rs             # Ring-buffer metric history
│   ├── memory.rs              # RAM and swap metrics
│   ├── network.rs             # Interface RX/TX rates
│   ├── process.rs             # Process sorting, filtering, tree state, signals
│   ├── sensors.rs             # Thermal component readings
│   └── units.rs               # Shared binary byte/rate formatting
├── theme/
│   ├── colors.rs              # Palette, alpha helpers, heat colors
│   ├── glass.rs               # Glass surface, button, and pill styles
│   └── mod.rs                 # Custom iced theme definitions
└── ui/
    ├── app.rs                 # Main app state, update, layout, subscriptions
    └── widgets/
        ├── cpu_cores.rs       # Per-core bars and activity dots
        ├── disk_bar.rs        # Disk donut gauges and capacity details
        ├── gpu_view.rs        # VRAM, GPU stats, utilization graph
        ├── graph.rs           # Canvas sparkline graphs
        ├── header.rs          # Host summary and header battery indicator
        ├── liquid_glass.rs    # Translucent glass container widget
        ├── network_view.rs    # RX/TX sparklines
        ├── panel.rs           # Panel header controls and dock bar
        ├── power_sensors.rs   # Sensor panel
        ├── process_table.rs   # Sortable/filterable virtualized process table
        ├── settings_panel.rs  # Layout/theme/compact/settings controls
        └── utilization_gauges.rs # CPU/GPU/memory radial gauges
```

The intended boundary is simple: `metrics/` collects and normalizes data, `ui/widgets/` renders data, and `app.rs` coordinates state, input, refresh, history persistence, and layout.

## Tech Stack

| Component | Choice |
|-----------|--------|
| Language | Rust 2021 |
| GUI | `iced` 0.13 with canvas, tokio, advanced, and image features |
| Windowing | `iced_winit` with Wayland support |
| System info | `sysinfo` |
| CLI | `clap` |
| Config | `serde`, `serde_json`, `toml` |
| Time | `chrono` |
| Color | `palette` plus project theme helpers |
| NVIDIA GPU | `nvml-wrapper`, dynamically loaded at runtime |
| Linux AMD/Intel GPU | sysfs discovery and metrics where exposed |
| macOS GPU | IOKit data via `ioreg` |

## Platform Support

| Capability | Linux | macOS | Windows |
|------------|-------|-------|---------|
| Desktop UI | Supported | Supported | Experimental |
| CPU and memory | Supported | Supported | Supported through `sysinfo` |
| Process table | Supported | Supported | Baseline support |
| Disk and network | Supported | Supported | Baseline support |
| Battery | Supported where exposed | Partial | Partial |
| Sensors | Platform dependent | Platform dependent | Platform dependent |
| AMD GPU | sysfs | IOKit baseline | Planned |
| NVIDIA GPU | NVML | NVML if available | NVML if available |
| Installer | `.deb` | Universal `.dmg` | `.msi` |

See `docs/platform-support.md`, `docs/platform-capability-matrix.md`, and `docs/gpu-support-matrix.md` for deeper detail.

## Application icons

The macOS bundle uses the 1× and 2× sizes of `assets/icons/rt-icon-tahoe.png`. Windows embeds ten sizes from 16 through 256 pixels in the executable. Linux uses the matching SVG and PNGs up to 512 pixels. Run `scripts/build-icons.sh` with ImageMagick 7 after replacing the PNG master and update the scalable SVG alongside it. The release workflow checks the embedded and installed icons before packaging.

## Release Process

Run the preflight checks on Linux before tagging a release.

```bash
cargo fmt --check
git diff --check
cargo check --locked
cargo clippy --all-targets --all-features --locked -- -D warnings
cargo test --locked
cargo build --release --locked
cargo deb --no-build
```

### Build the Windows installer

On Windows, install the .NET SDK and build the x64 MSI using PowerShell. The packaging script installs a pinned WiX tool under `target/wix`. CI tests installation, the installed file hash, the Start menu target, the application version and removal on a clean runner.

```powershell
cargo build --release --locked --target x86_64-pc-windows-msvc
./scripts/package-windows-msi.ps1 -Executable target/x86_64-pc-windows-msvc/release/rust_top.exe
```

### Prepare the macOS download

GitHub Actions checks the universal Mac build and its icons. **Only the DEB and MSI are published automatically.** Build the DMG on a signing Mac from the same commit as the tag.

Install a valid Developer ID Application identity in Keychain. Export its public certificate as DER to `signing/developer-id-application-current.cer` in this checkout, or set `RUSTTOP_SIGN_IDENTITY` to the identity's fingerprint. The explicit setting takes priority. When rotating certificates, replace the local public certificate and keep private keys in Keychain. Git ignores `signing/`.

Use a configured `asc` account or set `RUSTTOP_NOTARY_PROFILE` to a `notarytool` Keychain profile. The script signs and notarizes the app and the disk image separately. It verifies both stapled tickets, checks Gatekeeper and validates the mounted app before placing the DMG in `dist/`.

```bash
version=$(awk -F'"' '/^version = / {print $2; exit}' Cargo.toml)
RUSTTOP_APP_DIR="$PWD/dist" RUSTTOP_LOCKED=1 RUSTTOP_UNIVERSAL=1 \
  RUSTTOP_NOTARIZE=1 RUSTTOP_PACKAGE_DMG=1 ./scripts/build-macos-app.sh </dev/null
dmg="dist/RustTop-$version-macos.dmg"
./scripts/verify-macos-release.sh "$dmg" "$version"
```

### Publish

Tag the tested commit on `main`. Pushing the tag starts the release workflow.

```bash
git tag -a "v$version" -m "Release v$version"
git push origin "v$version"
```

Once GitHub has created the release, attach the verified DMG from the signing Mac. Put SHA-256 checksums in the release notes. The only uploaded files should be one DEB, one MSI and one DMG.

```bash
gh release upload "v$version" "$dmg"
gh release view "v$version" --json assets --jq '.assets[] | [.name, .digest] | @tsv'
```

## Troubleshooting

**No GPU panel on Linux?** AMD and Intel discovery use `/sys/class/drm/card*/device/`. NVIDIA requires installed NVIDIA drivers and NVML. Use `--no-gpu` if GPU probing is not useful on a host.

**No GPU panel on macOS?** macOS GPU telemetry depends on IOKit `IOAccelerator` data. You can inspect availability with:

```bash
ioreg -r -c IOAccelerator -l -w 0 | grep PerformanceStatistics
```

**Wayland rendering issue?** Force X11 for a quick comparison:

```bash
WAYLAND_DISPLAY= rust_top
```

**Linux icon not showing?** Refresh the icon cache:

```bash
sudo gtk-update-icon-cache -f -t /usr/share/icons/hicolor
```

**macOS Dock icon not refreshing?** Restart Finder and Dock:

```bash
killall Finder && killall Dock
```

## Contributing

Contributions are welcome. Useful areas include:

- Deeper Intel GPU telemetry.
- Windows-native GPU, process and sensor support.
- Apple Silicon GPU metrics.
- Flatpak completion.
- Additional package formats such as RPM, AppImage, Homebrew, winget, and Chocolatey.
- Accessibility, keyboard workflow, and performance profiling.

## License

MIT
