# RustTop roadmap

**Proposed on December 31, 2026** · [Current capabilities](README.md) · [Long-term technical backlog](docs/plans/RUSTTOP-V2.0-PLAN.md)

The next release should answer one question well. **When the machine slowed down, which processes changed most?** Keep the live dashboard easy to scan. Put the explanation one click away in the flight recorder.

This is the proposed delivery order. The older v2 plan remains a source of ideas, and the original v0.2 checklist is archived below. Version numbers express sequencing and carry no release dates.

## Starting point before 0.5.0

- The 0.4.1 dashboard already has Mini, movable panels, process tracking and an in-memory recorder covering 5, 15 or 60 minutes. The CLI can export snapshots and incident bundles. Those files do not restore a dashboard session.
- The [recorder](src/dashboard/history.rs) detects short events independently of the [alert engine](src/alerts.rs). The [API](src/api.rs) tracks sustained alerts across samples. A one-shot export has no prior observations.
- Full process rows survive for 90 seconds. Older samples can shrink to 64 rows, favoring selection and CPU activity. A memory spike can lose its most useful evidence.
- The End Process change is on `feat/end-process` at `ec7d822` in the reviewed checkout. Work on 0.5.0 is isolated on `feat/spike-detective` based on this commit. The earlier pull request remains separate.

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
| 0.5.x | **Export an event report** from the drawer with inline save status. Add `?` for keyboard help. | A user can preview and explicitly save the selected evidence with a versioned format, optional process-name redaction and no command lines or environment. Check the saved report against the displayed event. |
| 0.6 | **Save and reopen a recording** with its timeline, event evidence and gaps. Add comparison between selected times. | Round-trip a fixture, reject corrupt or unsupported archives gracefully and verify that replay cannot notify or control live processes. For arbitrary comparisons, retain a bounded mix of CPU, memory and I/O leaders plus the selected process. Label incomplete comparisons. |
| 0.7 | **Process inspector and app grouping.** Expand helpers, follow a watchlist and compare readings after a process ends. | Verify parent identity, restarts, missing counters and shared-memory caveats. Keep actions scoped to a single confirmed live process. Add disk and network rankings only where measured. |
| 0.8 | **Everyday desktop use.** Preferences, saved layouts, accessible palettes, opt-in notifications with snooze, menu bar or tray and compact laptop battery status. | Verify one notification per episode, graceful fallback without tray or battery, and predictable window restore and quit on each OS. |
| 0.9 | **Hardware and developer workflows.** Multi-GPU selection, Apple Silicon and Windows sensor coverage, then repeatable build comparisons and optional container grouping. | Distinguish identical devices with stable IDs, surface unavailable data honestly and measure collection cost. |
| 1.0 | **Stable cross-platform release.** Accessibility, performance, installer verification and platform documentation. | Publish measured overhead, support matrix and verified installation results on Linux, macOS and Windows. |

After 1.0, evaluate read-only remote monitoring and a mobile companion, longer-term growth and baseline analysis, and optional Spaghetti interactions. Keep remote access opt-in and treat memory growth as a trend requiring investigation.

## Implementation responsibilities

| Owner | Scope | Handoff |
| --- | --- | --- |
| Codex, lead | Shared CPU and RAM policy, recorder history, evidence calculation, dashboard wiring and integration checks | Supply synthetic fixtures and a read-only view model first. Own shared entry points and final review. |
| Claude | Alert policy design and compatibility review during planning | Codex implemented the alert rules and parity tests in this iteration. |
| Agy | Contextual event view, keyboard navigation, accessibility and interaction tests | Develop against fixtures, then verify the integrated view at small and large sizes. |

Keep the 0.4.1 dashboard as the visual reference. Preserve the dark surfaces, typography, gauge bands, restrained accents and default layout. Keep new views contextual and accessibility options opt-in.

The 0.5.0 implementation is local. [Recorder measurements](docs/recorder-performance.md) compare it with the previous dashboard. The 0.5.1 checkpoint adds event report preview, explicit JSON export, name redaction and keyboard help. The 0.6.0 checkpoint adds private recording files, read-only replay and comparisons between two readings. The 0.7.0 checkpoint adds the process inspector, expandable parent groups, per-process rankings and session watchlists. The 0.8.0 checkpoint adds optional desktop notifications and a tray menu, saved layouts, accessible palettes and battery status. The 0.9.0 checkpoint adds [GPU selection and platform sensors](docs/gpu-support-matrix.md), local build comparisons and optional Linux container groups.

## How we will verify the first release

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
