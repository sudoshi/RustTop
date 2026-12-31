# RustTop roadmap

**[RustTop 1.1.0](https://github.com/sudoshi/RustTop/releases/tag/v1.1.0)** · [Capabilities](README.md) · [Verification](docs/1.1-verification.md) · [Long-term ideas](docs/plans/RUSTTOP-V2.0-PLAN.md)

When a machine slows down, which processes changed most? RustTop keeps the live dashboard easy to scan and puts the evidence in the flight recorder. From 0.5 to 1.0 the work moved from explaining a spike to saving the session, following individual processes and verifying a desktop release across three operating systems.

## Version checkpoints

Each version has a separate development branch and a review by Claude and Agy. The next branch starts at the preceding reviewed commit. The links show native tests of matching source snapshots on a temporary QA branch. Those links may expire. The [1.0 verification record](docs/1.0-verification.md) preserves test counts, measurements and limitations. These are local development checkpoints. Distribution through GitHub Releases is a separate step.

| Version | Local branch | Tested code | Native checks |
| --- | --- | --- | --- |
| 0.5.0 | `feat/spike-detective` | `4a6fce3` | [Spike evidence and alerts](https://github.com/sudoshi/RustTop/actions/runs/53002456410) |
| 0.5.1 | `feat/0.5.1-event-reports` | `7f23821` | [Report preview and export](https://github.com/sudoshi/RustTop/actions/runs/53004003218) |
| 0.6.0 | `feat/0.6.0-recordings` | `1ddc2b7` | [Recording and replay](https://github.com/sudoshi/RustTop/actions/runs/53007536562) |
| 0.7.0 | `feat/0.7.0-process-inspector` | `7fa230f` | [Inspector, grouping and watches](https://github.com/sudoshi/RustTop/actions/runs/53009648128) |
| 0.8.0 | `feat/0.8.0-desktop` | `d5f34fb` | [Preferences and desktop integration](https://github.com/sudoshi/RustTop/actions/runs/53012925223) |
| 0.9.0 | `feat/0.9.0-hardware` | `0e0dd67` | [Hardware, containers and build comparisons](https://github.com/sudoshi/RustTop/actions/runs/53017498126) |
| 1.0.0 | `feat/1.0.0-stable` | `bf875f5` | [Keyboard access, text readings, memory and installers](https://github.com/sudoshi/RustTop/actions/runs/53027216180) |
| 1.1.0 | `feat/1.1.0-lan` | `235efe3` | [Paired LAN monitoring, startup and installers](https://github.com/sudoshi/RustTop/actions/runs/53047551359) |

Read the [performance results](docs/recorder-performance.md) and [platform matrix](docs/platform-capability-matrix.md) for measured costs and limits. The milestones below retain the original acceptance criteria.

## 1.1.0 · Compare machines on a trusted LAN

**F3** opens a separate [Local network view](docs/lan.md) for this computer and up to 16 paired machines. The original dashboard remains the default. Compare RAM, CPU and GPU load, available pressure and temperature readings, the fullest drive and network rates. Switch between current readings and 60-second trends.

The same binary provides an optional background agent. Enable sharing on each computer individually. Authorize viewers with one-time codes, revoke access independently and keep process control local. A separate, optional Windows service supports sharing before desktop sign-in.

The [1.1 checks](docs/1.1-verification.md) cover pairing, isolation from local actions, reconnection, the 16-machine limit, private IPv4 discovery on a virtual link, sign-in settings and installer behavior. Testing between physical computers and real desktop permission prompts remains open.

## Starting point before 0.5.0

- The 0.4.1 dashboard had Mini, movable panels, process tracking and an in-memory recorder covering 5, 15 or 60 minutes. The CLI exported snapshots and incident bundles. Those files could not restore a session.
- The recorder tracked short events independently of the alert engine. The API tracked sustained alerts across samples. A one-shot export had no prior observations.
- Full process rows survived for 90 seconds. Older samples kept up to 64 rows, favoring selection and CPU activity. A memory spike could lose its most useful evidence.
- Work on 0.5.0 started at `ec7d822` on `feat/end-process`. The earlier pull request remains separate.

## 0.5.0 · Explain CPU and memory spikes

**User experience.** Hover over a marker for a short preview. Click it or use `[` and `]` for a **What changed?** view in the existing detail area. Show the time, metric, threshold, baseline, observed value and up to five processes with the largest increases. Use words and signed values alongside color. Keep the rest of the timeline visible and leave the default layout unchanged.

> **Illustrative CPU event at 14:32:07**
>
> System CPU rose from 24% to 96%. The preceding baseline covers 60 seconds.
>
> The largest changes were Xcode (+38 percentage points) and Simulator (+21 points).

A row can highlight its process across recorded charts. Require an explicit return to live data and a matching process identity before enabling process actions. Hide the drawer and help in Mini and Edit. Let `Esc` dismiss the current layer in order, starting with any pending process confirmation, then filter, help, drawer and timeline hold. Keep `L` as the direct route back to live readings.

These are observed changes. Processes can overlap, share memory or disappear between samples. Avoid claiming a root cause or forcing changes to add up to the system total.

### One rule for each metric

Use one evaluation path for CPU and RAM with adapters for dashboard `Sample` and API/export `SystemMetrics`. Reuse the current sampler. Evaluate only incoming readings, using elapsed time per condition. Clear state on recovery, missing data or a sampling gap. Pausing recording breaks continuity. Scrubbing never re-evaluates old readings.

- **Bookmark** once after two continuous seconds at or above the configured threshold. Match the gauge glow to the same rule. CPU moves from 85% to the configured default of 90%. RAM stays at 90%. Document that setting `cpu_percent = 85.0` under `[alerts]` restores the previous marker threshold and also changes the CPU alert threshold.
- **Alert** once the configured duration elapses (default 10 seconds). Show active and cleared states. If a shorter duration fires first, associate the later bookmark with the same episode. Disabling alerts leaves bookmarks available. Desktop notifications stay off in this release.
- Keep the existing GPU load, thermal and upload markers. Defer new process rankings for those metrics until reliable counters exist. [Per-process network collection](src/dashboard/live.rs) currently depends on macOS, and GPU load is device-wide.

### Capture evidence while it is available

1. At the bookmark, compare the first two seconds of the episode with up to 60 continuous seconds immediately before onset. Use elapsed-time averages for CPU and the change in resident bytes from the last pre-event reading for RAM. Show the actual window and units. Label short baselines and show “Insufficient history” when no comparison is possible.
2. Match PID **and** start time. Normalize CPU by logical thread count. Rank measured increases only. Report starts and exits separately, including the busiest new process and its observed usage when available. Never treat a missing reading as zero.
3. Store a bounded summary with the bookmark before compaction. Include metric, onset and marker times, effective threshold, baseline and event readings, coverage and up to five rows with process key, name, before, after and delta. Expire it with the bookmark. This preserves a large increase even if the process never reaches the top 64 by total usage.

## Delivery order after 0.5.0

| Target | Deliverable | Condition for moving on |
| --- | --- | --- |
| 0.5.1 | **Export an event report** from the drawer with inline save status. Add `?` for keyboard help. | A user can preview and explicitly save the selected evidence with a versioned format, optional process-name redaction and no command lines or environment. Check the saved report against the displayed event. |
| 0.6 | **Save and reopen a recording** with its timeline, event evidence and gaps. Add comparison between selected times. | Round-trip a fixture, reject corrupt or unsupported archives gracefully and verify that replay cannot notify or control live processes. For arbitrary comparisons, retain a bounded mix of CPU, memory and I/O leaders plus the selected process. Label incomplete comparisons. |
| 0.7 | **Process inspector and app grouping.** Expand helpers, follow a watchlist and compare readings after a process ends. | Verify parent identity, restarts, missing counters and shared-memory caveats. Keep actions scoped to a single confirmed live process. Add disk and network rankings only where measured. |
| 0.8 | **Everyday desktop use.** Preferences, saved layouts, accessible palettes, opt-in notifications with snooze, menu bar or tray and compact laptop battery status. | Verify one notification per episode, graceful fallback without tray or battery, and predictable window restore and quit on each OS. |
| 0.9 | **Hardware and developer workflows.** Multi-GPU selection, Apple Silicon and Windows sensor coverage, then repeatable build comparisons and optional container grouping. | Distinguish identical devices with stable IDs, surface unavailable data honestly and measure collection cost. |
| 1.0 | **Stable cross-platform release.** Accessibility, performance, installer verification and platform documentation. | Publish measured overhead, support matrix and verified installation results on Linux, macOS and Windows. |
| 1.1 | **Read-only LAN monitoring.** Compare aggregate readings from paired computers. | Verify opt-in sharing, pairing and revocation, offline states, startup and installation on all three desktop platforms. Keep the original dashboard and remote process isolation intact. |

Ideas for later evaluation include a mobile companion, longer-term growth and baseline analysis, and optional Spaghetti interactions. Keep remote access opt-in and treat memory growth as a trend requiring investigation.

## Review and design

Codex led integration, implemented the shared alert policy and ran the native checks. Claude reviewed the data model, platform behavior and compatibility. Agy implemented the original event drawer and reviewed the interface and interaction paths. Both reviewed the version commits and follow-up corrections.

The 0.4.1 dashboard is the visual reference. The original dark surfaces, typography, gauge bands, restrained accents and default layout remain in place. New views open in context. Alternate palettes and desktop integrations are opt-in.

## Original spike investigation checks

| Scenario | Pass condition |
| --- | --- |
| Synthetic CPU and RAM spikes | A known CPU increase ranks by percentage points of whole-machine capacity. A large idle app does not outrank a fast-growing app on RAM change. Simultaneous events remain individually accessible. |
| Timing | At 250, 500 and 1,000 ms polling, the same input produces one marker per episode. Test a custom threshold, disabled alerts, alert durations below two seconds, a pause, a sampling gap and recovery. Never infer activity between widely spaced samples without disclosing resolution. |
| History | With more than 64 processes, a short-lived contributor remains visible after 90 seconds, even if its row is gone. PID reuse produces distinct identities. Short or missing baselines are labeled. Shortening the window drops expired evidence. |
| Interaction | Mouse and keyboard reach the same detail view. Check long names, resize, reduced motion, Mini, paused and live states. Replaying an event never triggers an alert or sends a process signal. |
| Compatibility | Run shared fixtures through both data sources. Preserve API and export JSON shapes, existing configuration files and recorder navigation. Test on Linux, macOS and Windows with missing sensors and GPU collection disabled. |
| Overhead | Compare idle and event-heavy runs against the previous version on the same machine with 1,000 simulated processes and a full 60-minute window. Record memory growth, dropped samples and UI latency. Verify bounded storage and no full-history scan on repaint. |

Before release, run `cargo fmt --check`, `cargo clippy --all-targets --all-features --locked -- -D warnings`, `cargo test --locked` and a release build. Record platform smoke results and document any gaps. Keep the existing DEB, notarized DMG and MSI distribution channels.

---

<details>
<summary>Historical roadmap for v0.1.1 through v0.2.0</summary>

The checklist below reflects the original plan. See the current milestones above for release decisions.

## Theme

**"Run anywhere, monitor everything."**

v0.1 proved the concept — a gorgeous system monitor that people actually want to look at. v0.2 closes the gaps that prevent RustTop from being someone's daily driver.

---

## Milestone 1: Complete GPU Coverage

- [ ] **Intel iGPU support** — Read from `/sys/class/drm/card*/device/` with vendor `0x8086`, expose utilization via `i915` perf counters or `xe` driver metrics. Covers the majority of Linux laptops.
- [ ] **Multi-GPU display** — Verify layout works cleanly when 2+ GPUs are detected (e.g., iGPU + discrete). Stack panels or tab between them.

## Milestone 2: Configuration

- [ ] **Config file** — `~/.config/rust_top/config.toml` with:
  - Refresh interval (default 500ms)
  - Panel visibility toggles (hide GPU, hide network, etc.)
  - Window size and position memory
  - Process table default sort field
- [ ] **Command-line flags** — `--interval`, `--no-gpu`, `--version`, `--help` via `clap`

## Milestone 3: Laptop & Power

- [ ] **Battery panel** — Charge percentage, time remaining, charging state, power draw. `sysinfo` already exposes battery data — just needs a widget.
- [ ] **Thermal overview** — CPU package temp, fan speeds (not just GPU). Read from hwmon or `sysinfo` sensors.

## Milestone 4: Process Management

- [ ] **Process detail expansion** — Press Enter on a selected process to see full command line, environment, open files, threads, parent PID, start time
- [ ] **Signal selection** — Choose signal to send (SIGTERM, SIGKILL, SIGSTOP, SIGCONT) instead of just kill
- [ ] **Tree view** — Optional parent/child process tree, toggled with `t`

## Milestone 5: Distribution

- [ ] **Publish to crates.io** — `cargo install rust_top` working end-to-end
- [ ] **AUR package** — PKGBUILD for Arch Linux users
- [ ] **Flatpak on Flathub** — Generate `cargo-sources.json`, submit to Flathub for review
- [ ] **macOS verification** — Ensure the binary builds and runs on macOS (iced + sysinfo are cross-platform, GPU panel gracefully degrades)
- [ ] **Homebrew formula** — For macOS users, once macOS build is verified

## Milestone 6: Polish

- [ ] **New screenshot** — Capture updated UI with keyboard shortcuts help bar, GPU panel, and process selection for README
- [ ] **Scroll-to-selection** — Auto-scroll process list when arrow keys move selection off-screen
- [ ] **Search highlight** — Highlight matching text in process names when filter is active
- [ ] **Swap panel** — Dedicated swap usage graph (currently folded into memory)
- [ ] **About dialog** — Version, license, links — shown with `?` key

---

## Non-Goals for v0.2.0

These are interesting but out of scope for this release:

- **Windows support** — Requires significant testing and GPU backend work. Revisit for v0.3.
- **Plugin system** — Custom metric panels (Docker, K8s, databases). Needs a stable internal API first.
- **Remote monitoring** — SSH or agent-based monitoring of other machines.
- **Logging / export** — CSV or JSON export of metric history.

---

## Release Criteria

v0.2.0 ships when:

1. Intel + AMD + NVIDIA GPUs all work (or gracefully degrade)
2. Config file exists and persists user preferences
3. Battery panel works on laptops
4. Published to crates.io and AUR
5. README screenshot reflects current UI
6. No panics on any tested Linux distribution

</details>
