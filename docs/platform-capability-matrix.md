# RustTop 1.0 feature matrix

Use the [platform guide](platform-support.md) for installers and file locations. The [verification record](1.0-verification.md) lists the machines and tests behind this table. Hardware, permissions and driver support affect which readings appear.

| Capability | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Dashboard, Mini, floating window and three layout slots | X11 or Wayland | Intel or Apple Silicon | x64 |
| Recorder, **What changed?**, reports, replay and comparisons | Yes | Yes | Yes |
| Process groups, inspector, rankings and eight watches | Yes | Yes | Yes |
| Process control with confirmation | Terminate, then optional force quit | Terminate, then optional force quit | Force quit |
| CPU, logical threads, memory, swap and processes | `sysinfo` | `sysinfo` plus memory pressure and core types where available | `sysinfo` |
| Disk capacity, filesystem activity and network rates | System counters | System counters | System counters |
| Per-process read and write rates | Where reported | Where reported | Where reported |
| Per-process network rates | Unavailable | `nettop` when accessible | Unavailable |
| Container groups | `--containers` with recognized cgroups | Unavailable | Unavailable |
| Battery charge and status | System power supply in sysfs, health when measurable | `pmset` internal battery | `GetSystemPowerStatus` |
| Temperatures | Components and GPU drivers | Components and IOAccelerator | Components, ACPI thermal zones and GPU drivers |
| AMD and Intel GPUs | DRM sysfs and hwmon | IOAccelerator | DXGI and PDH |
| NVIDIA GPUs | NVML | IOAccelerator if exposed | NVML or DXGI and PDH |
| Apple Silicon | — | Named performance and efficiency core counts and GPU counters when available | — |
| Optional tray or menu bar | StatusNotifierItem over D-Bus | Menu bar | Notification area |
| Minimize and show from tray | X11 only | Yes | Yes |
| Optional CPU and RAM notifications | Desktop notification service | Notification Center | Windows notifications |
| Text summary, keyboard navigation, reduced motion and alternate palettes | Yes | Yes | Yes |
| Exports, incident bundles, local HTTP API and Prometheus | Yes | Yes | Yes |
| Build measurement and offline comparison | Yes | Yes | Yes |

## Reading the data

- **Processes.** CPU in the live process table uses a core as the unit. The event drawer, inspector and time comparison use a share of the whole machine. A process identity combines PID and start time with one-second resolution. Watches stay on that identity when a PID is reused. Shared memory may count toward more than one process.
- **Gaps.** The recorder marks an interruption after a pause, a return from an archive or a sampling delay greater than twice the configured interval plus 150 ms. The default interval is 500 ms. Older process lists may be trimmed. Missing counters and incomplete comparisons are labeled.
- **Hardware.** A dash indicates that a value is unavailable. An integrated GPU may lack dedicated memory counters. An ACPI thermal zone describes the system and may differ from the CPU package. See [GPU and sensor coverage](gpu-support-matrix.md) for discovery, identity and priority rules.
- **Accessibility.** The dashboard draws on a single canvas. Individual controls are not exposed to screen readers. Use [keyboard navigation and aggregate text readings](../README.md#keyboard-access-and-text-readings) for those tasks.
- **Scope.** The API serves read-only metrics. Remote pairing, a remote dashboard, process-level GPU load, affinity changes and open-file inspection are outside the 1.0 feature set.
