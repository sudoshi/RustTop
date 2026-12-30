# RustTop — Beautiful System Monitor

## Project Status
Fully working Rust GUI system monitor built with `iced` (GPU-accelerated) and `sysinfo`.
Running on Ubuntu Linux with .deb packaging, GitHub Releases CI, and AMD GPU support verified.
DEB and MSI releases come from GitHub Actions; the notarized DMG is built locally.

## What's Built
- **Dashboard**: The only interface on every platform. CPU threads, CPU/RAM/GPU gauges, network, processes, thermals, storage, flight recorder and Mini mode. Never gate it by platform.
- **GPU (AMD + NVIDIA)**: AMD via sysfs (`/sys/class/drm/card*/device/`), NVIDIA via NVML (nvml-wrapper crate, dynamically loads libnvidia-ml). Both show utilization, VRAM, temp, clocks, power, fan. Auto-discovers at startup. Shows "No GPU detected" gracefully when none found.
- **Processes**: Sortable, filterable, selectable. Ending one needs a separate confirmation (`src/dashboard/end.rs`).
- **Keyboard Shortcuts**: See the table in README.md
- **Refresh**: 500ms interval

## Architecture
```
src/
├── main.rs                    # Entry point, mode selection
├── dashboard/                 # Window, state, input, panels, charts, recorder, sampling
└── metrics/                   # Data collection layer
    ├── collector.rs           # SystemMetrics orchestrator
    ├── cpu.rs, memory.rs      # Usage readings
    ├── disk.rs, network.rs    # Disk/network stats
    ├── gpu.rs                 # GPU metrics (AMD sysfs + NVIDIA NVML)
    └── process.rs             # Process list with sorting
```

## Packaging & Distribution
- **GitHub Actions CI**: `.github/workflows/release.yml` — builds on tag push, creates GitHub Release with binary + .deb
- **cargo-deb**: `[package.metadata.deb]` in Cargo.toml
- **Flatpak**: `io.github.sudoshi.RustTop.yml` manifest (needs `cargo-sources.json` from `flatpak-cargo-generator.py`)
- **crates.io**: Cargo.toml has repository, homepage, keywords, categories — ready for `cargo publish`
- **Desktop file**: `assets/rust_top.desktop`
- **Icons**: `assets/icons/rust_top.svg` + PNG at 48/128/256px
- **Post-install scripts**: `debian/postinst`, `debian/postrm`

## Known Issues to Watch For
- If iced fails to find a GPU backend on Linux, it falls back to tiny-skia (CPU rendering) — still works but slower
- Wayland vs X11: iced supports both, but if there are issues try `WAYLAND_DISPLAY= ./target/release/rust_top` to force X11
- The `$auto` depends in cargo-deb will properly detect shared lib deps when built natively on Linux
- AMD GPU sysfs paths may vary — `gpu.rs` auto-discovers by scanning `/sys/class/drm/card*/device/vendor` for 0x1002
- NVIDIA GPU requires NVIDIA drivers with libnvidia-ml.so — nvml-wrapper loads it dynamically at runtime, compiles fine without it
