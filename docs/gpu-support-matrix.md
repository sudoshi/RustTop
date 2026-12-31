# GPU and sensor coverage

Press **3** to open GPU details and **U** or **Next** to cycle adapters. Each card has its own load and temperature history. Jumping to a GPU event selects the first adapter that crossed the threshold at that moment. The event label counts other simultaneous crossings. A recording preserves the selected ID and the readings for each card. Old recordings without IDs retain their single GPU.

On Linux, RustTop initially prefers AMD, then NVIDIA, then Intel. On Windows it prefers NVIDIA through NVML, followed by DXGI adapters. Among AMD cards on Linux and among DXGI adapters on Windows, larger reported dedicated memory comes first. Ties use the device ID.

RustTop discovers up to 32 adapters when collection starts. Restart collection to discover newly attached hardware. IDs separate identical models within a session. They can change after a driver reload, reboot or hardware change. The display uses a dash for unavailable counters, leaves gaps in charts and keeps measured zero distinct. Use `--no-gpu` to bypass GPU discovery and polling.

| Platform | Discovery and identity | Measurements when exposed |
| --- | --- | --- |
| Linux AMD and Intel | DRM card, PCI address when available, otherwise DRM slot | Busy percentage, VRAM usage and capacity, hwmon temperatures, power and fan RPM, active clock. Intel drivers may expose only a subset. |
| Linux and Windows NVIDIA | NVML, PCI address where available, otherwise a session slot ordered by UUID | Utilization, VRAM, clock, temperature, power and fan percentage. RustTop keeps UUIDs out of the dashboard, recording and export. |
| Windows hardware adapters | DXGI adapter LUID. When NVML reports NVIDIA cards, DXGI handles other vendors. | PDH reports dedicated memory usage and engine utilization. RustTop sums task contributions on each physical engine and uses the busiest engine. A rate needs consecutive readings. Software adapters are excluded. |
| macOS Intel and Apple Silicon | IOAccelerator registry entry ID. Repeated nodes are counted once. | GPU activity, clock, temperature, fan, power and system memory when exposed. Dedicated VRAM requires an unambiguous profiler capacity and a matching usage counter. |

On Apple Silicon, CPU details show performance and efficiency core counts if both named levels are available. Temperature labels reported by the system may include separate performance and efficiency sensors. RustTop uses the hottest matching CPU sensor and can display a GPU sensor for a single accelerator. Reported shared memory stays separate from dedicated VRAM.

Windows firmware can expose ACPI thermal zones. The dashboard labels these readings as system temperature when no more specific CPU reading is available. The Windows collector uses [localized counter path resolution](https://learn.microsoft.com/en-us/windows/win32/api/pdh/nf-pdh-pdhaddenglishcounterw) and [formatted counter arrays](https://learn.microsoft.com/en-us/windows/win32/api/pdh/nf-pdh-pdhgetformattedcounterarrayw). Driver availability, permissions and virtualization can limit readings. See [snapshot and alert changes](api.md#gpu-and-sensor-fields).

## Collector measurements

See the [1.0 collector measurements](recorder-performance.md#native-collection) and [hosted checks](1.0-verification.md) for the most recent results. The figures below preserve the original 0.9 hardware checkpoint.

Run this test on an otherwise quiet machine. It measures time spent collecting a full dashboard sample, including the slower five-second refreshes. It excludes the wait between samples, the recorder and rendering. Linux includes a third pass with container discovery enabled.

```sh
cargo test --locked --release dashboard::benchmark::collector_cost -- --ignored --nocapture --test-threads=1
```

The 0.9.0 development run on Intel macOS used Rust 1.97.1, 30 samples per mode at 500 ms, with one visible GPU when enabled. The two runs were consecutive. Values are elapsed wall time on this machine.

| GPU polling | Median processes | Initialization | Median | 95th percentile | Maximum | Overruns / gaps |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Off | 945 | 60 ms | 22.54 ms | 41.16 ms | 51.87 ms | 0 / 0 |
| On | 943 | 437 ms | 44.33 ms | 74.24 ms | 86.14 ms | 0 / 0 |

An overrun means collection passed its next scheduled deadline. A gap means more than 1,150 ms between sample starts at this interval. Hardware-specific readings vary. Fixture tests exercise repeated names, reordered cards, missing counters, shared memory and separate device clocks. They cannot verify all driver and sensor combinations.
