# Flight recorder performance

## Recorder overhead on Intel macOS

The 1.0 recorder at `1763570` retained 7,201 readings and 630,280 process rows in a full one-hour window. After ten more simulated minutes, resident memory was **96.6 MiB** in the steady case and **94.4 MiB** with frequent CPU and RAM spikes. Each workload accepted all 8,401 inputs. These figures cover the test process and its recorder. They exclude the native collector, a visible window and any file being opened or saved.

The reference machine was an Intel Mac with 20 logical processors running macOS 26.4.1 and Rust 1.97.1. The 0.4.1 reference includes the end-process change at `ec7d822`. Each value is the median of three runs in fresh processes, built in release mode. Times are milliseconds and resident size is in MiB. The [test driver](../src/dashboard/benchmark.rs) applies the same workload to each version, using that version’s process list allocation strategy.

| Build and workload | Resident at start / 60 min / 70 min | Update p50 / p99 | Frame preparation p50 / p99 |
| --- | --- | --- | --- |
| 0.4.1 steady | 11.8 / 213.3 / 232.3 | 0.029 / 0.304 | 0.931 / 2.116 |
| 0.5.0 steady | 11.8 / 218.6 / 231.0 | 0.030 / 0.328 | 0.707 / 1.716 |
| 1.0.0 steady | 13.1 / 95.8 / 96.6 | 0.043 / 0.073 | 0.702 / 0.982 |
| 0.4.1 frequent spikes | 11.5 / 205.5 / 224.9 | 0.030 / 0.318 | 2.320 / 4.389 |
| 0.5.0 frequent spikes | 11.9 / 220.2 / 228.9 | 0.029 / 1.261 | 2.079 / 5.779 |
| 1.0.0 frequent spikes | 12.7 / 93.6 / 94.4 | 0.043 / 1.605 | 1.984 / 2.598 |

Capturing evidence increases the cost of the slowest updates during a spike. The one-hour overview keeps extrema in roughly 1,200 time buckets. Drawing the strip uses those summaries while detailed analysis still uses individual readings.

### Why memory changed

The first 1.0 build (`e51dcfa`) retained 274.3 MiB in the steady case and 255.8 MiB with spikes on this Mac. The recorder trimmed a 1,000-row list to 64 rows in place. The allocator could retain a large amount of memory between the small lists even though the row count stayed bounded.

In `c35dc24` the recorder moves the survivors into a separate short list. It returns one empty full-size list to the sampler and reuses one expired short list if no recording still references it. Neither thread waits on the other. When a saved snapshot holds a sample, the recorder copies it before compaction. A save can therefore use extra memory temporarily.

## Native collection

The Intel Mac collected 30 live samples per mode per run, at 500 ms intervals, with three fresh processes. Each column gives the median of the three results. Durations are elapsed milliseconds spent initializing or collecting. They include lower-frequency sensor and storage refreshes. They exclude the wait between samples, the recorder and rendering.

| GPU polling | Median processes | Initialization | Collection p50 | Collection p95 | Median of maxima | Overruns / gaps |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Off | 953 | 61 | 23.38 | 45.40 | 56.53 | 0 / 0 |
| On, one GPU | 952 | 404 | 44.74 | 76.67 | 83.16 | 0 / 0 |

An overrun means collection passed its next scheduled deadline. A gap means more than 1,150 ms between sample starts at this interval. Wall time includes blocking on OS commands. It cannot be converted directly to a percentage of CPU usage. The results depend on the machine, running processes, drivers and available counters.

See the [1.0 verification record](1.0-verification.md) for measurements on the hosted release binaries, including container discovery on Linux.

## Reproduce the measurements

Run each scenario separately from the project root.

```sh
cargo test --release --locked dashboard::benchmark::idle_hour -- --ignored --exact --nocapture
cargo test --release --locked dashboard::benchmark::spike_hour -- --ignored --exact --nocapture
cargo test --release --locked dashboard::benchmark::collector_cost -- --ignored --exact --nocapture
```

For 0.5.0 use the driver in `4a6fce3`. For 0.4.1 use the same early driver in a disposable checkout of `ec7d822`, declare it as a test module in `src/dashboard/mod.rs` and add the same `iced_tiny_skia` development dependency. Later versions added process fields and buffer reuse. The recorder prints raw bytes and microsecond timings in p50, p99, maximum order. The collector uses p50, p95, maximum.

- The driver simulates 70 minutes of readings at 500 ms with 1,000 processes and eight logical CPUs. The steady case has no events. The second case raises CPU and RAM for three seconds every ten seconds. A full hour contains 720 markers.
- All 8,401 injected readings were accepted in every run. The oldest ten minutes expired, leaving 7,201 samples including the endpoints. Resident memory includes allocator retention and can increase after the history length reaches its limit.
- Update time covers delivery to the dashboard, recording, evidence and compaction. Frame preparation covers pointer input and canvas geometry with the recorder open using the software renderer. The driver measures 100 frames after five warmups.
- This accelerated test excludes OS sampling, channel contention, GPU presentation and display latency. Use the separate native smoke checks to exercise the real collector and window.
