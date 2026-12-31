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
  <a href="#local-network">Local network</a> &bull;
  <a href="#features">Features</a> &bull;
  <a href="#installation">Installation</a> &bull;
  <a href="#building-from-source">Build</a> &bull;
  <a href="#configuration">Configuration</a> &bull;
  <a href="#architecture">Architecture</a> &bull;
  <a href="docs/api.md">API</a> &bull;
  <a href="ROADMAP.md">Roadmap</a>
</p>

![RustTop live dashboard showing CPU threads, load gauges, network traffic, processes, temperatures and storage](assets/screenshot.png)

<p align="center"><sub>Screenshots show the 1.1.0 interface with synthetic readings.</sub></p>

## Overview

RustTop is a desktop system monitor for Linux, macOS, and Windows. It pairs a GPU-accelerated `iced` interface with Rust-native collectors for CPU, memory, disk, network, process, GPU, battery, and sensor data.

RustTop opens the live dashboard at 1,623 × 860 points on first launch, excluding the title bar. It remembers later resizes. CPU threads are on the left, CPU, RAM and GPU gauges sit above network activity in the middle, and processes, thermals and storage are on the right. Resize the window to scale text and charts together. Extra vertical space adds process rows. The gaps between panels are 20% transparent by default.

[Download RustTop 1.1.0](#current-release) and press **F3** to [monitor several machines on your LAN](#local-network). See the [version checkpoints](ROADMAP.md), [platform guide](docs/platform-support.md) and [1.1 checks](docs/1.1-verification.md).

To investigate a spike, press `R` to show the recorder, then `[` to visit the latest event. A CPU or memory spike opens **What changed?** with the largest measured increases. **X** previews a shareable report. **L** takes you back to live readings.

### Live dashboard

The default polling interval is **500 ms**. Pass `--interval 1000` for one second. On macOS, per-process traffic refreshes about every two seconds. CPU frequency, additional temperature sensors and storage capacity refresh about every five seconds. A dash marks an unavailable reading or an average with insufficient history.

CPU thread bars and all three gauges use the displayed percentage. Green covers values below 33%, yellow starts at 33%, and red starts at 67%. The colors blend when a reading changes bands. Press `A` to toggle animation or launch with `--reduce-motion`.

| Control | Action |
|---|---|
| `?` or `F1` | Open keyboard help. `Tab` switches pages and `Esc` closes the current view. |
| `F2` | Copy a plain-text reading from the full dashboard. |
| `F3` or `--lan` | Open Local network. From Preferences, `F3` opens Sharing directly. |
| `M` or `--mini` | Switch to Mini. Press `M` again to restore the full window size. |
| `F` | Float the dashboard above other windows or pin Mini. |
| `E` | Arrange panels, gauges and the CPU divider. Drag them or use `Tab` and the arrow keys. `Backspace` resets the layout. Press `E` again to finish. |
| `T` | Toggle transparent gaps. |
| `1` through `4` | Inspect CPU, RAM, GPU or network details. Press `U` to cycle GPUs. |
| `/` | Filter by process name or PID. `Delete` and `Backspace` edit the query. `Enter` accepts the selected match or the first result. |
| `↑` and `↓` in the table | Select a row and keep it in view. `Page Up`, `Page Down`, `Home` and `End` move farther. Click a row to follow it or scroll to browse. |
| `S` and `V` in the table | Advance to the next sort column or reverse its order. You can also click a column heading. |
| `I` | Inspect the selected process. Without a selection, open individual rankings. |
| `G` or `J` | Show app groups or individual rankings. Use `1`–`4` to choose a metric. |
| `,` | Open Preferences for layout slots, palettes, the tray and notifications. |
| `W` | Open the watchlist. In the inspector, `V` adds or removes a watch. |
| `K` or `Delete` | End the selected process. Confirm with `Enter` or the button. `Esc` cancels. If it keeps running, repeat to force quit. On Windows this always force quits. |
| `Space` | Pause or resume recording. |
| `R` | Show or hide the recorder. With the live recorder open, `Y` cycles through 5, 15 and 60 minutes. Shortening the window discards older readings. |
| Hover or click a chart | Preview a moment or hold it for inspection. |
| `←` and `→` | Step through recorded samples. |
| `[` and `]` | Jump between events. CPU and RAM markers open **What changed?** |
| `↑` and `↓` | Select a process in the event drawer. Press `Esc` to close the drawer and keep the timeline position. |
| `X` | Preview an event report from the CPU or RAM drawer. |
| `O` | Open Recordings. Press `S` there to save the current buffer, or choose a file and press `Enter` to open it. |
| `B` then `D` | Mark a reading as A, move to another time and compare it with A. |
| `L` | Return to live readings. In an offline launch, jump to the last saved sample. |

The recorder starts with a 15-minute window and keeps the full process list for 90 seconds. Older samples keep up to 64 processes, including the selected process and a mix of CPU, memory, disk and network leaders where measured. The buffer remains in memory until you explicitly save a copy. Layout, window size, recorder duration, transparency and motion settings are saved beside the configuration file in `config.dashboard.json`.

### Mini mode

Press **M** or launch with `--mini` for the three gauges, their averages, network rates, storage, temperatures and the busiest process in a small window. **F** pins it above other windows.

<p align="center">
  <img src="docs/images/mini.png" width="438" alt="Mini mode with CPU, RAM and GPU gauges, averages, network rates, storage and temperatures">
</p>

### Keyboard access and text readings

Press **F2** to copy the live reading or a held sample. Click a chart or step with the arrows to hold a time first. Hover alone only previews it. For clipboard access, leave Mini, Arrange, text filtering and any open tools. The text includes the timestamp, CPU, memory, selected GPU load, available temperatures, battery, transfer rates and process count. It omits process names, PIDs, hardware IDs, mount points and interface names. A trimmed list or a gap is labeled.

For a terminal or text reader, run `rust_top --summary`. To read a recording without opening a window, run `rust_top --replay path/to/file.rusttop --summary`. This prints its last sample. Both commands skip configuration, preferences and the API. The live command waits half a second for counters and accepts `--no-gpu`.

The canvas does not expose individual controls to screen readers. The text summary covers aggregate readings. You can also enlarge the window, disable motion with **A**, or opt into higher contrast and labeled load bands in **Preferences**.

### What changed during a spike

![Flight recorder held on a CPU spike, with What changed? listing the processes that grew and the new process that started](docs/images/recorder.png)

Press **R** and hover over a CPU or RAM marker for a preview. Click the marker to see up to five processes with the largest measured increases. Click again to cycle through events at the same time. Choose a row to follow that process in the charts where readings are available. Press **L** to return to the latest sample. Process controls require live, unpaused readings.

- **CPU** compares the average over the start of the spike with up to 60 seconds immediately beforehand. The drawer uses percentage points (pp) of total machine capacity. For example, a process moving from 2% to 40% adds 38 pp.
- **RAM** compares resident bytes at the marker with the last reading before the spike. Shared memory and system caches can make process totals differ from system usage.
- **Coverage** depends on the polling interval. The recorder saves each summary as the marker fires so it survives process list compaction. A process needs comparable readings to rank. Starts and exits compare PID and start time from the oldest CPU baseline reading or the last pre-spike RAM reading to the marker. The busiest newcomer appears separately. Its CPU figure uses the event average when available, otherwise the labeled marker reading. An incomplete count flags existing processes with missing CPU readings. Changes between samples can go unseen. The results show correlation.

CPU and RAM markers appear once per episode after two seconds at or above the configured threshold. Sustained alerts appear in the toolbar after `[alerts].min_duration_seconds` (10 by default). Setting `enabled = false` disables sustained alerts and keeps the bookmarks. Pausing or losing sampling continuity resets the timers. Desktop notifications are off by default.

**Migration from 0.4.1.** The CPU marker and glow now use the same threshold as CPU alerts. The default moves from 85% to 90%. To restore the earlier marker threshold, set `cpu_percent = 85.0` in the existing `[alerts]` section. This also changes CPU alerts. The RAM default remains 90%.

### Event reports

Open **What changed?** and choose **Export** or press **X**. Preview holds that event even when the recorder rolls forward. **N** toggles process names, hidden by default for every report. PIDs and process start times remain in the report. Review them before sharing. No command lines or environment variables are collected for the report.

Press **Enter** or choose **Save JSON** to write a new file in `reports/` beside the configuration file. The saved filename appears in the drawer. Press **C** to copy the full path. **Esc** dismisses the preview. Reports use the `rusttop.event` format and schema version 1. They contain the marker time, effective threshold, baseline, metric and units, measured changes, and process churn. `marker_at` records the sampling date, time and UTC offset in RFC 3339 format. `onset_ms` and `marker_ms` measure elapsed milliseconds from the start of that sampling session. The filename uses the save time. A null baseline means that no earlier comparison was available.

### Recordings and comparisons

Use **R → Files** or **O**. **S** saves the current buffer, including gaps and original event evidence, to a new `.rusttop` file in `recordings/` beside the configuration. Treat recordings as private. They include process names, PIDs, start times, disk mount points, device and interface names. To share just an event with names hidden, export a report instead.

Select a recording with the arrow keys and press **Enter**. Opening a recording suspends collection and shows the recorded timeline. **L** restores the prior live buffer with a gap at the next reading. Process controls remain disabled until a fresh live reading arrives. You can also run `rust_top --replay path/to/file.rusttop` for an entirely offline session. Replay never sends alerts, starts the API or controls a process.

To compare two times, click the timeline, choose **Mark A**, move to a second reading and choose **Compare**. Without a mark, comparison uses the preceding sample. Press **1–4** to rank by CPU, memory, disk or network. The table shows the largest absolute changes with their signs, matching both PID and known start time. CPU is a share of the whole machine. Disk and network use combined rates. Missing readings stay unavailable. “Partial” flags gaps, trimmed lists, unmatched processes or unavailable measurements. The comparison counts rows found only on one side, and shows the busiest verified process found only in B with its absolute reading. A missing row can also mean the list was trimmed. A mark expires when its sample leaves the buffer. An open comparison stays frozen.

The `rusttop.recording` format uses gzip-compressed JSON Lines with a schema version 1 header followed by one line per sample. RustTop checks timestamps, ordering, bookmarks and the gzip checksum before switching sessions. The limits are 16,000 samples, 2.5 million process observations, 8 MiB per line and 512 MiB uncompressed. Select a shorter window if a recording exceeds them.

### Process inspector and watchlist

Select a row and choose **Inspect** or press **I**. The panel shows process status, start time, verified parent when available, whole-machine CPU share, resident memory, and separate read, write, receive and send rates. The two readings start up to 60 seconds apart. Mark A in the recorder to use a specific earlier sample. Changes are measured from the first reading to the last one observed. Missing measurements stay blank or show a dash.

- **V** keeps these readings on a watchlist of up to eight processes for this session. **W** shows the list. You can open a watch after its process exits. A new process using the same PID has a different identity when its start time changes. Start times have one-second resolution. Unknown start times disable watches and process control. Each archive has a separate watchlist.
- **G** groups processes under the highest observed parent below the system launcher. Click a group, or use the arrows and **Enter**, to see its members. Grouping describes process ancestry. It can split an application across several groups. Shared pages can contribute to more than one resident-memory total.
- **J** ranks individuals by CPU, resident memory, combined disk I/O or combined network traffic. Disk rates require an observed counter. Network rates currently require macOS. A group with only some counters shows a lower bound. Trimmed recordings may omit helpers. Older files without parent data show individuals.
- **Enter** on an individual detail follows that identity in the normal charts. Group and inspector views cannot end processes. Ending a process requires one confirmed selection in the live dashboard.

### Desktop preferences

Press **comma** in the full dashboard, or open **? → Preferences**. The **Original** palette keeps the 0.4.1 surfaces and gauge bands. **C** cycles through Original, High contrast and Blue and gold. The two alternatives also label load bands with words. **A** turns gauge motion on or off and **T** toggles transparency.

- **Layouts.** Arrange panels with **E** and adjust the rail width. Leave Arrange, open Preferences, press **S** and choose **1**, **2** or **3** to save or replace a layout. Press a number without **S** to apply it. Other preferences and the recorder stay as they were.
- **Notifications.** Turn them on with **N** or set `desktop_notifications = true` under `[alerts]`. The dashboard remembers an explicit override beside the TOML file. Setting `enabled = false` always wins. **Z** snoozes for 15 minutes or resumes. Each sustained CPU or RAM episode requests one notification, with a single banner for simultaneous crossings. Banners contain system percentages only. Paused, previewed, held, snoozed and archived readings send no notifications. There is no catch-up. The OS controls delivery and may require permission.
- **Menu bar or tray.** Turn it on with **P** in Preferences. It shows CPU and memory, offers snooze and lets you quit. On macOS, Windows and X11 it can minimize and restore the window. On Wayland use the desktop’s window switcher. Closing the window still quits. Linux needs a D-Bus session and a desktop that displays StatusNotifierItem icons. Normal window controls work without a tray host.
- **Battery.** Thermals shows the first available system battery percentage. A plus sign means charging. The readout disappears when charge data is unavailable.

Preferences save automatically beside the configuration file. A standalone `--replay` session leaves those files alone, disables the tray and never starts live monitoring.

### Local network

Watch this computer and up to 16 paired machines in one window. Sort by RAM, CPU, GPU, temperature, storage or network traffic. Press **T** in Machines for [60-second trends](docs/images/lan-trends.png). **F3** returns to the original dashboard.

![Example LAN dashboard with five online computers and one offline, using synthetic readings](docs/images/lan-machines.png)

The agent is part of RustTop 1.1. Sharing starts off. Install or build the same version on each computer.

1. **On the computer to monitor**, open **F3 → Sharing**, check its name and select **Start sharing**. To run in the background across sign-ins, leave **Keep sharing after the window closes** on and enable **Start agent at sign-in**.
2. Select **Create code**. On the viewing computer, open **F3 → Add machine**, choose the advertised computer or type its private IPv4 address, enter the six digits and select **Pair machine**. Each code is good for one pairing within two minutes.
3. Repeat for other computers. Use **Access** to revoke a viewer or forget a machine. **Stop sharing** disconnects viewers and preserves pairings for next time.

The viewer receives aggregate readings only. Process lists, files, remote commands and process actions stay out of LAN monitoring. Use it on a trusted network. The pairing and encryption have not had an independent security review. Stop sharing before you upgrade or uninstall. The [setup guide](docs/lan.md) covers firewall rules, startup options, the Windows service, terminal commands and removal.

### Hardware and developer tools

Press **3** for GPU details, then **U** or **Next** to choose another adapter. The gauge, temperatures, history, averages and replay follow its ID. Cards with the same name stay separate. A missing counter appears as a dash. Press **1** for CPU details, including performance and efficiency core counts when macOS provides them. See [GPU and sensor coverage](docs/gpu-support-matrix.md) for device limits and [API changes](docs/api.md#gpu-and-sensor-fields) for nullable measurements.

On Linux, start with `rust_top --containers` to enable cgroup lookup. Press **G** and then **H** to switch between apps and recognized containers. The switch appears when the sample has container data. **Enter** expands a group, even with one member. RustTop reads local cgroup membership for new process identities and checks again every five seconds. It recognizes Docker, Podman, containerd and CRI-O patterns, subject to namespace visibility and permissions. Unknown memberships are skipped. Only session numbers enter recordings. Paths and runtime IDs stay out of the file. No daemon connection is needed.

To compare builds, use the same command, machine, polling interval and cache state before and after a change. Choose a new output file outside the project each time so build scripts do not treat it as changed input.

```sh
rust_top --measure-build ../before.json -- cargo build --locked
# Apply the change and restore comparable build conditions.
rust_top --measure-build ../after.json -- cargo build --locked
rust_top --compare-builds ../before.json ../after.json
```

RustTop runs the program after `--` directly and returns its exit code when available. The program inherits the terminal. Reports contain elapsed time, machine characteristics, sampling coverage, aggregate CPU and memory, and exit status. Command arguments, environment variables and process names are excluded. The offline comparison prints JSON with **candidate minus baseline** differences and warns about failed builds, limited coverage or mismatched machines. Other activity affects whole-machine totals. Fast commands can finish between samples. Missing CPU measurements remain null. Use `--interval 250` before `--measure-build` for shorter tasks.

## Current Release

[RustTop 1.1.0](https://github.com/sudoshi/RustTop/releases/tag/v1.1.0) includes the dashboard and the optional background agent in one installer. Install it on each computer you want to monitor. Sharing is off by default. See the [pairing guide](docs/lan.md) to connect your first machine.

The dashboard keeps the 0.4.1 layout and colors by default. Existing configuration files still load. Settings for the retired Classic interface are ignored.

| Platform | Download |
|---|---|
| Debian or Ubuntu x86_64 with glibc 2.39 or later | [Debian package (.deb)](https://github.com/sudoshi/RustTop/releases/download/v1.1.0/rust-top_1.1.0-1_amd64.deb) |
| macOS on Intel or Apple Silicon | [Signed and notarized universal disk image (.dmg)](https://github.com/sudoshi/RustTop/releases/download/v1.1.0/RustTop-1.1.0-macos.dmg) |
| Windows x64 | [Windows installer (.msi)](https://github.com/sudoshi/RustTop/releases/download/v1.1.0/RustTop-1.1.0-windows-x64.msi) |

## Features

- **Live gauges** - CPU, RAM and GPU load with color bands and optional animation.
- **CPU threads** - Usage bars and recent history for every thread.
- **Network** - Current and historical receive and transmit rates.
- **Local network** - Compare paired computers with a read-only viewer and optional background agent.
- **Processes** - Sort, filter, scroll, end a process or follow it through recorded samples.
- **Thermals and storage** - Temperatures where the system exposes them, capacity and disk throughput.
- **Flight recorder** - Inspect spikes, export evidence, reopen saved recordings and compare two samples.
- **Inspector** - Expand process families, rank resource use and keep the last readings for up to eight processes after they exit.
- **Desktop tools** - Save three layouts and opt into a tray, sustained alert notifications or alternate palettes.
- **Build comparison** - Record and compare elapsed time and whole-machine utilization for two commands.
- **Exports** - JSON and CSV snapshots, JSONL history samples and incident bundles from the command line.
- **Optional local API** - Default-off HTTP API with JSON snapshots, active alerts, health checks and Prometheus metrics. The server requires a bearer token. Only `/health` is public.

## Installation

Download the [installer for your system](#current-release). Check the SHA-256 hash against the [release notes](https://github.com/sudoshi/RustTop/releases/tag/v1.1.0) before installing.

### Debian and Ubuntu

From the directory containing the downloaded package, run the following commands. You can also launch RustTop from your desktop application menu.

```bash
sudo apt install ./rust-top_1.1.0-1_amd64.deb
rust_top
```

### macOS

Open the DMG, drag `RustTop.app` into Applications and eject the disk image. The same installer works on Intel and Apple Silicon.

### Windows

Open the x64 MSI and approve installation to Program Files. Launch RustTop from the Start menu. You can remove it in **Settings → Apps → Installed apps**. The 1.1.0 Windows installer is unsigned. The optional [Windows service](docs/lan.md#windows-service) starts only after an administrator enables it.

### From Source

The crate is not published to crates.io yet. Until then, install from GitHub Releases or build from source.

## Building From Source

### Prerequisites

The native verification runs use Rust 1.97.1. Install a Rust toolchain with rustup.

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

On Ubuntu or Debian, install the development libraries.

```bash
sudo apt install -y build-essential pkg-config libfontconfig1-dev \
    libxkbcommon-dev libwayland-dev libvulkan-dev
```

macOS requires Xcode Command Line Tools and Rust. Windows release builds use the MSVC Rust target.

### Build And Run

```bash
# Run from the root of this checkout.
cargo build --release --locked
./target/release/rust_top
```

### Build A Debian Package

```bash
cargo install cargo-deb --locked --version 3.8.0
cargo build --release --locked
cargo deb --no-build
sudo apt install ./target/debian/rust-top_1.1.0-1_amd64.deb
```

### Build A macOS App Bundle

Use a separate test bundle for a local build. This leaves any installed copy in place.

```bash
RUSTTOP_SIGN_IDENTITY=- RUSTTOP_LOCKED=1 ./scripts/build-macos-app.sh </dev/null
open target/adhoc/RustTop.app
```

The script’s `--install` option replaces `/Applications/RustTop.app`. For a distributable build, follow the [DMG instructions](#prepare-the-macos-download).

## CLI Usage

Run `rust_top --help` for all options. If you built from source, use `./target/release/rust_top` in place of `rust_top`. A launch without flags opens the dashboard unless the configuration enables the headless API.

```bash
# GUI
rust_top

# Open the LAN viewer. This leaves sharing off on a fresh installation.
rust_top --lan

# Custom config and refresh interval
rust_top --config ./rusttop.toml --interval 500

# Disable GPU collection
rust_top --no-gpu

# Print one reading, or the last sample of an offline recording
rust_top --summary
rust_top --replay path/to/file.rusttop --summary

# Export one snapshot and exit
rust_top --export-json snapshot.json
rust_top --export-csv snapshot.csv
rust_top --export-json snapshot.json --export-csv snapshot.csv

# Append one JSONL history sample and exit
rust_top --record-history

# Write an incident bundle directory and exit
rust_top --incident-bundle rusttop-incident

# Set RUSTTOP_API_TOKEN to the same private value in both terminals.
# In one terminal, start the local API.
rust_top --api --api-addr 127.0.0.1:9977 --api-token="$RUSTTOP_API_TOKEN"

# In the other terminal, request a snapshot or metrics.
curl -H "Authorization: Bearer $RUSTTOP_API_TOKEN" http://127.0.0.1:9977/api/v1/snapshot
curl -H "Authorization: Bearer $RUSTTOP_API_TOKEN" http://127.0.0.1:9977/metrics
```

Incident bundles include the host name, process names and a tail of local history if present. Review their contents before sharing. The `--record-history` JSONL file stores snapshots for export. To open a timeline later, save a `.rusttop` file in the [recorder](#recordings-and-comparisons).

## Configuration

RustTop creates a TOML config when needed. See [per-platform file locations](docs/platform-support.md#local-files) or choose a path with `--config`.

```bash
rust_top --config ./rusttop.toml
```

The following file shows the main settings.

```toml
[refresh]
interval_ms = 500

[panels]
gpu = true                   # false skips GPU collection in exports and the API

[process_table]
default_sort = "cpu"
sort_ascending = false

[history]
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

`[process_table]` sets the process order in exports and the API. `[history]` applies to `--record-history`, and `[alerts]` sets the thresholds used by exports, the API and dashboard CPU and RAM events. The dashboard saves its own layout in `config.dashboard.json`.

## Architecture

```text
src/
├── api.rs                     # Default-off local HTTP API and Prometheus endpoint
├── alerts.rs                  # Sustained-threshold alert engine
├── builds.rs                  # Aggregate build measurement and comparison
├── config.rs                  # TOML config, CLI, runtime options
├── desktop.rs                 # Native tray and notification adapters
├── export.rs                  # JSON/CSV snapshots, JSONL history, incident bundles
├── main.rs                    # Entry point and mode selection
├── lan/                       # Agent, pairing, discovery, aggregate readings and startup
├── dashboard/                 # The desktop interface
│   ├── mod.rs                 # Window, state, input and layout
│   ├── machines/              # LAN table, trends, sharing and viewer access
│   ├── panels.rs              # Threads, network, thermals, storage and process panels
│   ├── navigation.rs          # Keyboard control of rows and layout
│   ├── summary.rs             # Clipboard and command-line text readings
│   ├── settings.rs            # Palettes, layout slots and desktop options
│   ├── companion.rs           # Tray and alert state
│   ├── charts.rs              # Gauges and charts
│   ├── end.rs                 # Ending the selected process
│   ├── history.rs             # Flight recorder samples and event markers
│   ├── devices.rs             # GPU identity, selection and event tracking
│   ├── overview.rs            # Bounded chart summaries
│   ├── evidence.rs            # CPU and RAM comparisons at each marker
│   ├── report.rs              # Redacted event reports
│   ├── tools.rs               # Help, report preview and contextual input
│   ├── drawer.rs              # What changed? view and row selection
│   ├── inspect.rs             # Detail views and recorder controls
│   ├── archive.rs             # Versioned recording files
│   ├── library.rs             # Read-only replay and file controls
│   ├── compare.rs             # Comparisons between selected samples
│   ├── inspector.rs           # Process inspection and rankings
│   ├── families.rs            # Parent identity and group totals
│   ├── containers.rs          # Optional Linux container membership
│   ├── watch.rs               # Bounded watchlist readings
│   └── live.rs                # Background sampling
└── metrics/                   # Data collection with no GUI dependencies
    ├── battery.rs             # Battery capacity/health/status
    ├── collector.rs           # SystemMetrics orchestration
    ├── cpu.rs                 # CPU totals, per-core usage
    ├── disk.rs                # Mount points, capacity, disk I/O rates
    ├── gpu.rs                 # AMD/NVIDIA/Intel/macOS GPU telemetry
    ├── memory.rs              # RAM and swap metrics
    ├── network.rs             # Interface RX/TX rates
    ├── pdh.rs                 # Windows performance counters
    ├── process.rs             # Process list and sorting
    ├── sensors.rs             # Thermal component readings
    └── units.rs               # Shared binary byte/rate formatting
```

`metrics/` collects and normalizes data. `dashboard/` samples it on a background thread and handles rendering, input and saved layout.

## Tech Stack

| Component | Choice |
|-----------|--------|
| Language | Rust 2021 |
| GUI | `iced` 0.13 with canvas, tokio, advanced, and image features |
| Windowing | `iced_winit` with Wayland support |
| System info | `sysinfo` |
| CLI | `clap` |
| Config | `serde`, `serde_json`, `toml` |
| LAN discovery | `mdns-sd` |
| LAN pairing and encryption | `spake2`, `snow` |
| Tray and notifications | `tray-icon`, `notify-rust` |
| Time | `chrono` |
| NVIDIA GPU | `nvml-wrapper`, dynamically loaded at runtime |
| Linux AMD/Intel GPU | sysfs discovery and metrics where exposed |
| macOS GPU | IOKit data via `ioreg` |
| Windows GPU and thermal zones | DXGI adapters and PDH counters when available |

## Platform Support

The desktop, recorder, text summaries, process tools, exports and local API run on all three targets. Hardware counters and desktop integration vary. In particular, per-process network rates require macOS and container grouping requires Linux.

- [Platform guide and file locations](docs/platform-support.md)
- [Feature matrix](docs/platform-capability-matrix.md) and [GPU and sensor coverage](docs/gpu-support-matrix.md)
- [LAN and installer checks](docs/1.1-verification.md), [1.0 checks](docs/1.0-verification.md) and [measured recorder overhead](docs/recorder-performance.md)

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

On Windows, install the .NET SDK and build the x64 MSI using PowerShell. The packaging script installs a pinned WiX tool under `target/wix`. CI checks the installed file hash, Start menu target and notification ID, version, text output, window startup, normal close and removal on a clean runner.

```powershell
cargo build --release --locked --target x86_64-pc-windows-msvc
./scripts/package-windows-msi.ps1 -Executable target/x86_64-pc-windows-msvc/release/rust_top.exe
```

### Prepare the macOS download

GitHub Actions mounts a universal test image, verifies the copied app, opens its window and removes it. The ad hoc image ends in `-adhoc.dmg` and stays on the runner. Unsigned images end in `-unsigned.dmg`. Developer ID builds without notarization end in `-unnotarized.dmg`. Test builds refuse to overwrite an existing image or checksum. Only a notarized build can use the distribution filename.

**Only the DEB and MSI are published automatically.** Build the DMG on a signing Mac from the same commit as the tag.

Install a valid Developer ID Application identity in Keychain. Export its public certificate as DER to `signing/developer-id-application-current.cer` in this checkout, or set `RUSTTOP_SIGN_IDENTITY` to the identity's fingerprint. The explicit setting takes priority. When rotating certificates, replace the local public certificate and keep private keys in Keychain. Git ignores `signing/`.

Use a configured `asc` account or set `RUSTTOP_NOTARY_PROFILE` to a `notarytool` Keychain profile. Install both Rust targets with `rustup target add x86_64-apple-darwin aarch64-apple-darwin`. The script signs and notarizes the app and the disk image separately. It verifies both stapled tickets, checks Gatekeeper and validates the mounted app before placing the DMG in `dist/`.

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

**No GPU reading on Linux?** AMD and Intel discovery use `/sys/class/drm/card*/device/`. NVIDIA requires installed NVIDIA drivers and NVML. Use `--no-gpu` if GPU probing is not useful on a host.

**No GPU reading on macOS?** macOS GPU telemetry depends on IOKit `IOAccelerator` data. You can inspect availability with:

```bash
ioreg -r -c IOAccelerator -l -w 0 | grep PerformanceStatistics
```

**Wayland rendering issue?** Force X11 for a quick comparison:

```bash
env -u WAYLAND_DISPLAY -u WAYLAND_SOCKET rust_top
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
- Verification on more Windows adapters and Apple Silicon systems.
- Flatpak completion.
- Additional package formats such as RPM, AppImage, Homebrew, winget, and Chocolatey.
- Accessibility, keyboard workflow, and performance profiling.

## License

MIT
