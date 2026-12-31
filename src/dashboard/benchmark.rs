//! Compare recorder overhead in release mode. Run each scenario in a fresh process
//! for independent resident memory measurements. See docs/recorder-performance.md.
use super::*;
use crate::config::RustTopConfig;
use clap::Parser;
use std::hint::black_box;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

fn resident(sys: &mut System) -> u64 {
    let id = Pid::from_u32(std::process::id());
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[id]),
        true,
        ProcessRefreshKind::nothing().with_memory().without_tasks(),
    );
    sys.process(id).map_or(0, |p| p.memory())
}

fn profile(busy: bool) {
    let cli = Cli::parse_from(["rust_top", "--reduce-motion", "--no-gpu"]);
    let runtime = RuntimeOptions::from_config_and_cli(RustTopConfig::default(), &cli, None);
    let mut app = App::new(&runtime, &cli);
    app.recorder = true;
    app.log.span = 3_600_000;
    let mut fixture = Sample {
        threads: vec![22.; 8],
        total: 32 << 30,
        tasks: (0..1000)
            .map(|i| live::Process {
                container: None,
                parent: None,
                key: (i + 100, 42),
                name: format!("synthetic-{i}").into(),
                cpu: 0.,
                memory: 500_000,
                status: sysinfo::ProcessStatus::Run,
                io: Some([i as u64, 0]),
                net: None,
            })
            .collect(),
        ..Default::default()
    };
    let mut templates = std::mem::take(&mut fixture.tasks);
    let mut sys = System::new();
    let initial = resident(&mut sys);
    let mut after_fill = 0;
    let mut updates = Vec::with_capacity(8401);
    let mut missed = 0;
    for n in 0..=8400 {
        fixture.ms = n * 500;
        let high = busy && n % 20 >= 14;
        fixture.cpu = if high { 93. } else { 22. };
        fixture.ram = fixture.cpu;
        for (i, task) in templates.iter_mut().enumerate() {
            task.cpu = ((i * 13) % 80) as f32 / 1000.;
            if high && i < 20 {
                task.cpu += 30.;
                task.memory = 20_000_000;
            } else {
                task.memory = 500_000;
            }
        }
        // Use the same handoff as the real sampler, including reuse after 90 s.
        let mut sample = fixture.clone();
        sample.tasks = app.log.buffer.take(templates.len());
        sample.tasks.extend_from_slice(&templates);
        let msg = Msg::Reading(Arc::new(sample));
        let start = Instant::now();
        let _ = app.update(msg);
        updates.push(start.elapsed().as_nanos());
        missed += usize::from(app.log.last() != fixture.ms);
        if n == 7200 {
            after_fill = resident(&mut sys);
        }
    }
    let after_roll = resident(&mut sys);
    assert_eq!(app.log.data.len(), 7201);
    assert_eq!(
        app.log.data.iter().map(|s| s.tasks.len()).sum::<usize>(),
        630_280
    );
    assert!(app
        .log
        .data
        .iter()
        .all(|s| s.tasks.capacity() <= if s.archived { 64 } else { 1024 }));
    assert_eq!(missed, 0);
    assert_eq!(app.log.events.len(), if busy { 720 } else { 0 });
    let renderer = Renderer::Secondary(iced_tiny_skia::Renderer::new(Font::DEFAULT, 16.into()));
    let mut frames = Vec::new();
    for i in 0..105 {
        let start = Instant::now();
        let point = p(100. + 10. * i as f32, app.strip().center_y());
        let _ = app.update(Msg::Move(point));
        black_box(canvas::Program::draw(
            &app,
            &(),
            &renderer,
            &Theme::Dark,
            Rect::with_size(app.viewport),
            mouse::Cursor::Available(p(point.x * app.scale(), point.y * app.scale())),
        ));
        if i >= 5 {
            frames.push(start.elapsed().as_nanos());
        }
    }
    let stats = |v: &mut [u128]| {
        v.sort_unstable();
        [50, 99, 100].map(|p| v[(v.len() * p).div_ceil(100) - 1] / 1000)
    };
    eprintln!(
        "recorder busy={busy} rows={} events={} missed={missed} rss_bytes=[{initial},{after_fill},{after_roll}] update_us={:?} frame_us={:?}",
        app.log.data.len(), app.log.events.len(), stats(&mut updates), stats(&mut frames)
    );
}

#[test]
#[ignore = "70 simulated minutes, run in release mode"]
fn idle_hour() {
    profile(false);
}

#[test]
#[ignore = "70 simulated minutes, run in release mode"]
fn spike_hour() {
    profile(true);
}

/// Wall time inside the real collector, including slower 5-second refreshes.
/// No process names, device labels, paths or hardware identifiers are printed.
#[test]
#[ignore = "15 seconds of live sampling per mode, run in release mode"]
fn collector_cost() {
    let interval = Duration::from_millis(500);
    for (enabled, groups) in [
        (false, false),
        (true, false),
        #[cfg(target_os = "linux")]
        (true, true),
    ] {
        let cold = Instant::now();
        let mut collector = live::Collector::new(enabled);
        #[cfg(target_os = "linux")]
        if groups {
            collector.set_containers(Some(containers::Registry::default()));
        }
        let init_ms = cold.elapsed().as_millis();
        let origin = Instant::now();
        let mut deadline = origin + interval;
        let mut costs = vec![];
        let mut devices = 0;
        let mut tasks = vec![];
        let mut overruns = 0;
        let mut gaps = 0;
        let mut last = None;
        for _ in 0..30 {
            std::thread::sleep(deadline.saturating_duration_since(Instant::now()));
            let now = Instant::now();
            let s = black_box(collector.collect(origin));
            costs.push(now.elapsed().as_micros());
            devices = devices.max(s.gpus().filter(|g| !g.id.is_empty()).count());
            tasks.push(s.tasks.len());
            if last.replace(s.ms).is_some_and(|t| s.ms - t > 1150) {
                gaps += 1;
            }
            deadline += interval;
            if deadline < Instant::now() {
                overruns += 1;
                deadline = Instant::now() + interval;
            }
        }
        costs.sort_unstable();
        tasks.sort_unstable();
        eprintln!("collector gpu={enabled} containers={groups} init_ms={init_ms} devices={devices} processes={} samples={} overruns={overruns} gaps={gaps} collect_us=[{},{},{}]",
            tasks[14], costs.len(), costs[14], costs[28], costs[29]);
        if !enabled {
            assert_eq!(devices, 0);
        }
    }
}
