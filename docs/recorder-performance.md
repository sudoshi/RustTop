# Flight recorder performance

## 0.5.0 checkpoint

Measured on an Intel Mac using macOS 26 and Rust 1.97.1 in release mode. The reference is 0.4.1 with the end-process change at `ec7d822`. Both versions used the same [test driver](../src/dashboard/benchmark.rs). Each number is the median of three runs in fresh processes. Times are in milliseconds. Memory is resident size for the whole test process in MiB.

| Build and workload | Resident at start / 60 min / 70 min | Update p50 / p99 | Frame preparation p50 / p99 |
| --- | --- | --- | --- |
| 0.4.1 steady | 11.8 / 213.3 / 232.3 | 0.029 / 0.304 | 0.931 / 2.116 |
| 0.5.0 steady | 11.8 / 218.6 / 231.0 | 0.030 / 0.328 | 0.707 / 1.716 |
| 0.4.1 frequent spikes | 11.5 / 205.5 / 224.9 | 0.030 / 0.318 | 2.320 / 4.389 |
| 0.5.0 frequent spikes | 11.9 / 220.2 / 228.9 | 0.029 / 1.261 | 2.079 / 5.779 |

The 0.5.0 update cost rises at the 99th percentile as the recorder calculates the process deltas. In the frequent-spike run, p99 frame preparation also rose by 1.39 ms. The one-hour overview keeps extrema in about 1,200 time buckets so repaint work stays independent of the number of samples in each bucket. Detailed analysis still uses individual readings.

## Reproduce the measurements

Run each scenario separately from the project root.

```sh
cargo test --release --locked dashboard::benchmark::idle_hour -- --ignored --exact --nocapture
cargo test --release --locked dashboard::benchmark::spike_hour -- --ignored --exact --nocapture
```

For comparison with the earlier revision, copy the test driver into a disposable checkout of that revision, declare it as a test module in `src/dashboard/mod.rs`, and add the same `iced_tiny_skia` development dependency. The driver prints raw bytes and microsecond timings in p50, p99, maximum order.

- The driver simulates 70 minutes of readings at 500 ms with 1,000 processes and eight logical CPUs. The steady case has no events. The second case raises CPU and RAM for three seconds every ten seconds. A full hour contains 720 markers.
- All 8,401 injected readings were accepted in every run. The oldest ten minutes expired, leaving 7,201 samples including the endpoints. Resident memory includes allocator retention and can increase after the history length reaches its limit.
- Update time covers delivery to the dashboard, recording, evidence and compaction. Frame preparation covers pointer input and canvas geometry with the recorder open using the software renderer. The driver measures 100 frames after five warmups.
- This accelerated test excludes OS sampling, channel contention, GPU presentation and display latency. Use the separate native smoke checks to exercise the real collector and window.
