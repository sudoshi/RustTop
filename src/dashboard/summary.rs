//! A short text alternative to the canvas. The same formatter serves the
//! clipboard, a one-shot reading and the final sample of an offline recording.
use super::*;
use std::io::{self, Write};

fn reading(s: &Sample, device: &str, mode: &str) -> String {
    let when = s.recorded_at.as_ref().unwrap_or(&s.time);
    let mut lines = vec![
        format!("RustTop. {mode}. {when}"),
        format!(
            "CPU: {:.1}% across {} logical processors.",
            s.cpu,
            s.threads.len()
        ),
        format!(
            "Memory: {:.1}% used, {:.2} of {:.2} GiB.",
            s.ram,
            s.used as f64 / 1073741824.,
            s.total as f64 / 1073741824.
        ),
    ];
    let selected = s.gpus().position(|g| g.id == device);
    let gpu = s.device(device);
    let card = match selected {
        Some(i) if !s.other_gpus.is_empty() => {
            format!("GPU {} of {}", i + 1, s.other_gpus.len() + 1)
        }
        _ => "GPU".into(),
    };
    lines.push(match gpu.and_then(|g| g.busy) {
        Some(percent) => format!("{card}: {percent:.1}% utilized."),
        None => format!("{card}: load unavailable."),
    });
    for (label, value) in [
        ("CPU", s.cpu_temp),
        ("System", s.system_temp),
        ("GPU", gpu.and_then(|g| g.temp)),
    ] {
        if let Some(temp) = value {
            lines.push(format!("{label} temperature: {temp:.1} degrees Celsius."));
        }
    }
    if let Some(battery) = s.battery {
        let status = if battery.charging { ", charging" } else { "" };
        lines.push(format!("Battery: {}%{status}.", battery.percent));
    }
    let rates = |values: [u64; 2]| values.map(|v| v as f64 / 1024.);
    let [down, up] = rates(s.network);
    let [read, write] = rates(s.io);
    lines.push(format!("Network: {down:.1} KiB/s down, {up:.1} KiB/s up."));
    if !s.disks.is_empty() {
        lines.push(format!(
            "Disk: {read:.1} KiB/s read, {write:.1} KiB/s written."
        ));
    }
    let partial = if s.archived { " (partial list)" } else { "" };
    lines.push(format!("Processes: {}{partial}.", s.tasks.len()));
    if s.gap_before {
        lines.push("There was a gap before this reading.".into());
    }
    lines.join("\n")
}

pub(crate) fn run(cli: &Cli) -> io::Result<()> {
    let text = if let Some(path) = cli.replay.as_deref() {
        let log = archive::Recording::load(path)?.into_history();
        reading(
            log.get(log.last()),
            &log.devices.selected,
            "Last recorded sample",
        )
    } else {
        let mut collector = live::Collector::new(!cli.no_gpu);
        // Allow the OS counters to advance after the initial refresh.
        let start = Instant::now();
        std::thread::sleep(Duration::from_millis(500));
        let s = collector.collect(start);
        reading(&s, &s.gpu.id, "Snapshot")
    };
    writeln!(io::stdout().lock(), "{text}")
}

impl App {
    pub(super) fn summary_text(&self) -> String {
        let state = if self.replay.is_some() {
            "Recording"
        } else if self.hold.is_some() {
            "Held reading"
        } else if self.paused {
            "Paused"
        } else if self.resume_after.is_some() || self.stale() {
            "Last reading, waiting for live data"
        } else {
            "Live"
        };
        let mut text = reading(self.log.get(self.held()), &self.log.devices.selected, state);
        if state == "Live" {
            for (name, active) in ["CPU", "Memory"].into_iter().zip(self.log.active) {
                if active {
                    text.push_str(&format!("\n{name} alert active."));
                }
            }
        }
        text
    }
}
