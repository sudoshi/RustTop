use super::*;
use crate::config::RustTopConfig;
use clap::Parser;

fn app() -> App {
    let cli = Cli::parse_from(["rust_top"]);
    let runtime = RuntimeOptions::from_config_and_cli(RustTopConfig::default(), &cli, None);
    App::new(&runtime, &cli)
}

fn sample(ms: u64, percent: f32) -> Sample {
    Sample {
        ms,
        threads: vec![percent; 20],
        cpu: percent,
        ram: percent,
        gpu: live::Gpu {
            busy: Some(percent),
            ..Default::default()
        },
        ..Default::default()
    }
}

#[test]
fn load_bands_and_smooth_crossings() {
    let color = |v| Load::between(v, v, 1.).color;
    for (v, expected) in [
        (0., 0x53dc8e),
        (32., 0x53dc8e),
        (33., 0xffdc51),
        (66., 0xffdc51),
        (67., RED),
        (100., RED),
    ] {
        assert_eq!(color(v), expected);
    }
    for (from, to) in [(0., 100.), (100., 0.)] {
        let mid = Load::between(from, to, 0.5);
        assert_eq!(mid.percent, 50.);
        assert_eq!(mid.color, color(50.));
        let quarter = Load::between(from, to, 0.25);
        assert_ne!(quarter.color, mid.color);
        assert_ne!(quarter.color, color(from));
    }
}

#[test]
fn gauges_use_same_bands_in_live_and_replay() {
    let mut a = app();
    assert_eq!(a.interval, Duration::from_millis(500));
    a.motion = false;
    for (ms, pct) in [(500, 32.), (1000, 33.), (1500, 67.)] {
        let _ = a.update(Msg::Reading(Arc::new(sample(ms, pct))));
        for metric in 0..3 {
            assert_eq!(
                a.animated(a.snapshot(None), metric),
                Some(Load::between(pct, pct, 1.))
            );
        }
    }
    a.motion = true;
    a.seek(1000);
    let mut next = sample(2000, 0.);
    next.gpu.busy = None;
    let _ = a.update(Msg::Reading(Arc::new(next)));
    assert_eq!(a.animated(a.snapshot(None), 2).unwrap().color, 0xffdc51);
    a.hold = None;
    assert!(a.animated(a.snapshot(None), 2).is_none());
    let _ = a.update(Msg::Pause);
    let _ = a.update(Msg::Reading(Arc::new(sample(2500, 80.))));
    assert_eq!(a.log.last(), 2000);
}

#[test]
fn resize_preserves_hit_targets_trace_gap_and_mini_restore() {
    let mut a = app();
    assert_eq!(a.viewport, Size::new(1623., 860.));
    let _ = a.update(Msg::Reading(Arc::new(sample(500, 50.))));
    for size in [a.viewport, Size::new(1950., 1100.), Size::new(1600., 1280.)] {
        let _ = a.update(Msg::Resize(size));
        let z = a.scale();
        assert!(z > 1.);
        let pt = a.card(1).center();
        assert_eq!(
            a.hit(a.map_point(p(pt.x * z, pt.y * z))),
            Some(Drag::Card(1))
        );
        let (spark, bar) = a.thread_graphs(a.tile(0), 19);
        assert!(bar.y >= spark.y + spark.height + 4.);
        assert!(bar.y + bar.height <= a.base_y());
        assert!((a.processes().x + a.processes().width + 16. - size.width / z).abs() < 0.01);
        let _ = a.update(Msg::Toggle);
        assert!(a.mini);
        let _ = a.update(Msg::Resize(MINI));
        let _ = a.update(Msg::Toggle);
        assert_eq!(a.viewport, size);
    }
}

#[test]
fn narrow_process_table_keeps_ten_digit_pids_clear_of_memory() {
    let mut a = app();
    let _ = a.update(Msg::Reading(Arc::new(sample(500, 50.))));
    for size in [FULL, Size::new(1024., 650.), Size::new(1623., 860.)] {
        let _ = a.update(Msg::Resize(size));
        for split in [SPLIT, MAX_SPLIT] {
            a.split = split;
            let cols = a.columns();
            if split == SPLIT {
                let b = a.processes();
                assert_eq!(cols[2], b.x + b.width * 0.67);
            }
            assert!(cols[3] - cols[2] >= 81.);
            assert!(cols[2] - cols[1] >= 100.);
            for j in [2, 3] {
                let _ = a.update(Msg::Down(p(cols[j] - 10., ROW_TOP - 17.)));
                assert_eq!(a.sort, j);
            }
        }
    }
}

#[test]
fn scrolled_selection_follows_identity_across_sort_changes_and_pid_reuse() {
    let mut a = app();
    let mut s = sample(500, 0.);
    s.tasks = (1..=50)
        .map(|pid| live::Process {
            container: None,
            parent: None,
            key: (pid, 42),
            name: format!("test{pid}").into(),
            cpu: pid as f32,
            memory: 0,
            status: sysinfo::ProcessStatus::Run,
            io: None,
            net: None,
        })
        .collect();
    let _ = a.update(Msg::Reading(Arc::new(s.clone())));
    let q = p(a.processes().x + 30., ROW_TOP + 8.);
    let _ = a.update(Msg::Wheel(q, 4));
    let _ = a.update(Msg::Down(q));
    assert_eq!(a.selected, Some((46, 42)));
    s.ms = 1000;
    s.tasks[45].cpu = 0.;
    let _ = a.update(Msg::Reading(Arc::new(s.clone())));
    assert_eq!(a.snapshot(None).focus, Some((46, 42)));
    s.ms = 1500;
    s.tasks[45].key.1 = 43;
    let _ = a.update(Msg::Reading(Arc::new(s)));
    assert!(a.log.get(1500).find(a.selected.unwrap()).is_none());
    a.seek(500);
    assert_eq!(
        a.log.get(a.held()).find(a.selected.unwrap()).unwrap().cpu,
        46.
    );
}

#[cfg(unix)]
mod ending {
    use super::*;
    use crate::dashboard::end::Stage;
    use iced::keyboard::{key::Named, Key as K};
    use std::process::{Child, Command};

    fn press(a: &mut App, key: K) {
        let _ = a.update(Msg::Key(key));
    }
    fn k() -> K {
        K::Character("k".into())
    }
    fn child(script: &str) -> Child {
        let child = Command::new("sh").args(["-c", script]).spawn().unwrap();
        std::thread::sleep(Duration::from_millis(200));
        child
    }
    fn started(pid: u32) -> u64 {
        let id = sysinfo::Pid::from_u32(pid);
        let mut sys = sysinfo::System::new();
        sys.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[id]), true);
        sys.process(id).unwrap().start_time()
    }
    fn selecting(key: Key) -> App {
        let mut a = app();
        let mut s = sample(500, 0.);
        s.tasks = vec![live::Process {
            container: None,
            parent: None,
            key,
            name: "target".into(),
            cpu: 0.,
            memory: 0,
            status: sysinfo::ProcessStatus::Run,
            io: None,
            net: None,
        }];
        let _ = a.update(Msg::Reading(Arc::new(s)));
        let q = p(a.processes().x + 30., ROW_TOP + 8.);
        let _ = a.update(Msg::Down(q));
        assert_eq!(a.selected, Some(key));
        a
    }
    fn exited(child: &mut Child) -> bool {
        (0..40).any(|_| {
            std::thread::sleep(Duration::from_millis(50));
            child.try_wait().unwrap().is_some()
        })
    }

    #[test]
    fn needs_confirmation_and_can_be_cancelled() {
        let mut target = child("exec sleep 30");
        let mut a = selecting((target.id(), started(target.id())));
        press(&mut a, K::Named(Named::Enter));
        assert_eq!(a.ending.stage, Stage::Idle);
        // Repeating the shortcut never confirms it.
        press(&mut a, k());
        press(&mut a, k());
        assert_eq!(a.ending.stage, Stage::Confirm);
        press(&mut a, K::Named(Named::Escape));
        press(&mut a, K::Named(Named::Enter));
        assert_eq!(a.ending.stage, Stage::Idle);
        // A hidden confirmation cannot be accepted.
        press(&mut a, k());
        a.detail = Some(0);
        press(&mut a, K::Named(Named::Enter));
        assert_eq!(a.ending.stage, Stage::Idle);
        assert!(target.try_wait().unwrap().is_none());
        a.detail = None;
        press(&mut a, K::Named(Named::Enter));
        assert_eq!(a.ending.stage, Stage::Idle);
        assert!(target.try_wait().unwrap().is_none());
        press(&mut a, k());
        press(&mut a, K::Named(Named::Enter));
        assert_eq!(a.ending.stage, Stage::Sent);
        assert!(exited(&mut target));
    }

    #[test]
    fn buttons_escalate_to_force_quit() {
        let mut target = child("trap '' TERM; while :; do sleep 0.1; done");
        let mut a = selecting((target.id(), started(target.id())));
        let click = |a: &mut App, b: Rect| {
            let _ = a.update(Msg::Down(b.center()));
        };
        // Two clicks in the same place cancel instead of confirming.
        let first = a.end_button();
        click(&mut a, first);
        click(&mut a, first);
        assert_eq!(a.ending.stage, Stage::Idle);
        for force in [false, true] {
            for _ in 0..2 {
                let b = a.end_button();
                click(&mut a, b);
            }
            assert_eq!((a.ending.stage, a.ending.force), (Stage::Sent, force));
            if !force {
                std::thread::sleep(Duration::from_millis(300));
                assert!(target.try_wait().unwrap().is_none());
            }
        }
        assert!(exited(&mut target));
    }

    #[test]
    fn refuses_reused_and_reserved_pids() {
        let mut target = child("exec sleep 30");
        for (key, expected) in [
            ((target.id(), started(target.id()) - 60), Stage::Gone),
            ((target.id(), started(target.id()) - 1), Stage::Gone),
            ((target.id(), 0), Stage::Idle),
            ((0, 0), Stage::Idle),
            ((1, 0), Stage::Idle),
        ] {
            let mut a = selecting(key);
            press(&mut a, K::Named(Named::Delete));
            press(&mut a, K::Named(Named::Enter));
            assert_eq!(a.ending.stage, expected);
        }
        assert!(target.try_wait().unwrap().is_none());
        target.kill().unwrap();
        target.wait().unwrap();
    }
}

mod spikes {
    use super::*;
    use iced::keyboard::key::Named;

    fn task(pid: u32, cpu: f32, memory: u64) -> live::Process {
        live::Process {
            container: None,
            parent: None,
            key: (pid, 1),
            name: format!("Synthetic {pid}").into(),
            cpu,
            memory,
            status: sysinfo::ProcessStatus::Run,
            io: None,
            net: None,
        }
    }

    fn spike(ms: u64, high: bool) -> Arc<Sample> {
        let mut s = sample(ms, if high { 96. } else { 24. });
        s.threads = vec![s.cpu; 4];
        s.gpu.busy = None;
        s.tasks = vec![
            task(10, if high { 160. } else { 8. }, 9000),
            task(
                11,
                if high { 84. } else { 0. },
                if high { 4000 } else { 1000 },
            ),
        ];
        Arc::new(s)
    }

    #[test]
    fn dashboard_uses_custom_thresholds_even_with_alerts_disabled() {
        let cli = Cli::parse_from(["rust_top", "--no-gpu", "--reduce-motion"]);
        let mut config = RustTopConfig::default();
        config.alerts.enabled = false;
        config.alerts.cpu_percent = 80.;
        config.alerts.memory_percent = 98.;
        config.alerts.min_duration_seconds = 0;
        let runtime = RuntimeOptions::from_config_and_cli(config, &cli, None);
        let mut a = App::new(&runtime, &cli);
        for ms in (0..=3000).step_by(500) {
            let mut s = sample(ms, 80.);
            s.gpu.busy = None;
            let _ = a.update(Msg::Reading(Arc::new(s)));
        }
        assert_eq!(a.log.active, [false, false]);
        assert_eq!(a.log.events, [(2000, 0)]);
        assert_eq!(a.log.evidence[&(2000, 0)].threshold, 80.);
        assert!(a.log.high(3000, 0));
        assert!(!a.log.high(3000, 1));
        assert!(!a.motion);
    }

    #[test]
    fn irregular_cpu_samples_are_weighted_by_elapsed_time() {
        let mut h = History::new(500);
        for (ms, cpu) in [
            (0, 10.),
            (250, 50.),
            (1000, 90.),
            (1500, 98.),
            (2500, 94.),
            (3000, 92.),
        ] {
            let mut s = sample(ms, cpu);
            s.threads = vec![cpu; 2];
            s.tasks = vec![task(77, cpu * 2., 0)];
            h.push(Arc::new(s), None);
        }
        let e = &h.evidence[&(3000, 0)];
        assert_eq!(e.baseline_ms, 1000);
        assert_eq!(e.baseline, Some(40.));
        assert_eq!(e.value, 95.);
        assert_eq!(e.rows[0].delta, 55.);
    }

    #[test]
    fn cpu_churn_uses_the_full_baseline_and_reports_missing_samples() {
        let mut h = History::new(500);
        for ms in (0..=62_000).step_by(500) {
            let mut s = sample(ms, if ms >= 60_000 { 93. } else { 12. });
            s.threads = vec![s.cpu; 2];
            if ms < 40_000 {
                s.tasks.push(task(17, 0., 0));
            } else {
                // Launched 20s before onset. Busy throughout the episode but idle
                // at the exact instant the bookmark fires.
                let busy = (60_000..62_000).contains(&ms);
                s.tasks.push(task(18, if busy { 120. } else { 0. }, 1000));
            }
            if ms != 30_000 {
                s.tasks.push(task(20, 5., 1000));
            }
            h.push(Arc::new(s), None);
        }
        let cpu = &h.evidence[&(62_000, 0)];
        assert_eq!((cpu.started, cpu.exited, cpu.incomplete), (1, 1, 1));
        assert_eq!(cpu.newcomer, Some(("Synthetic 18".into(), 60.)));
        assert!(!cpu.newcomer_at_marker);
        assert!(cpu.rows.is_empty());
        let ram = &h.evidence[&(62_000, 1)];
        assert_eq!((ram.started, ram.exited, ram.incomplete), (0, 0, 0));
    }

    #[test]
    fn ranks_normalized_increases_and_tracks_sustained_alerts() {
        for step in [250, 500, 1000] {
            let mut h = History::new(step);
            for ms in (0..=70_000).step_by(step as usize) {
                h.push(spike(ms, ms >= 60_000), None);
                assert_eq!(h.active, [ms >= 70_000; 2]);
                assert_eq!(h.high(ms, 0), ms >= 62_000);
            }
            assert_eq!(h.events, [(62_000, 0), (62_000, 1)]);
            let cpu = &h.evidence[&(62_000, 0)];
            assert_eq!(cpu.baseline_ms, 60_000);
            assert_eq!((cpu.baseline, cpu.value), (Some(24.), 96.));
            assert_eq!((cpu.rows[0].delta, cpu.rows[1].delta), (38., 21.));
            let ram = &h.evidence[&(62_000, 1)];
            assert_eq!(ram.rows.len(), 1);
            assert_eq!((ram.rows[0].key, ram.rows[0].delta), ((11, 1), 3000.));
            h.push(spike(70_000 + step, false), None);
            assert_eq!(h.cleared, Some(70_000 + step));
            assert_eq!(h.active, [false; 2]);
        }
    }

    #[test]
    fn no_false_baseline_on_gaps_and_pause() {
        let mut h = History::new(500);
        h.push(spike(500, false), None);
        for ms in (3000..=5000).step_by(500) {
            h.push(spike(ms, true), None);
        }
        assert_eq!(h.evidence[&(5000, 0)].baseline, None);
        h.interrupt();
        for ms in (5500..=7500).step_by(500) {
            h.push(spike(ms, true), None);
        }
        assert_eq!(h.evidence[&(7500, 1)].baseline, None);
        assert!(!h.high(6000, 0));
        h.push(spike(8000, false), None);
        for ms in (8500..=10500).step_by(500) {
            h.push(spike(ms, true), None);
        }
        assert_eq!(h.evidence[&(10500, 0)].baseline_ms, 3000);
    }

    #[test]
    fn compaction_keeps_a_mix_of_measured_leaders_and_selected_process() {
        let mut h = History::new(500);
        let mut s = sample(0, 12.);
        s.tasks = (1..=120).map(|id| task(id, id as f32, 0)).collect();
        s.tasks[0].memory = 1 << 30;
        s.tasks[1].io = Some([200_000, 0]);
        s.tasks[2].net = Some([0, 400_000]);
        h.push(Arc::new(s), None);
        h.push(Arc::new(sample(91_000, 12.)), Some((4, 1)));
        let archived = h.get(0);
        assert!(archived.archived);
        assert_eq!(archived.tasks.len(), 64);
        for pid in [1, 2, 3, 4, 120] {
            assert!(archived.find((pid, 1)).is_some());
        }
    }

    #[test]
    fn rollover_reuses_empty_buffers_and_preserves_shared_samples() {
        let mut h = History::new(500);
        h.span = 300_000;
        let make = |ms, mut tasks: Vec<live::Process>| {
            assert!(tasks.is_empty());
            tasks.extend((1..=100).map(|id| task(id, id as f32, ms)));
            Arc::new(Sample {
                tasks,
                ..sample(ms, 10.)
            })
        };
        let sampler = h.buffer.clone();
        let first = make(0, sampler.take(100));
        let allocation = first.tasks.as_ptr();
        h.push(first, None);
        h.push(make(91_000, sampler.take(100)), None);
        let short = h.get(0).tasks.as_ptr();
        let next = sampler.take(100);
        assert_eq!(allocation, next.as_ptr());
        assert_eq!(h.get(0).tasks.capacity(), 64);
        h.push(make(182_000, next), None);
        let saved = archive::Recording::capture(&h);
        // A pending save owns the original lists, including the full 182 s reading.
        h.push(make(273_000, sampler.take(100)), None);
        h.push(make(364_000, sampler.take(100)), None);
        let restored = saved.into_history();
        assert_eq!(restored.get(0).tasks.as_ptr(), short);
        assert_eq!(restored.get(0).tasks.len(), 64);
        assert_eq!(restored.get(182_000).tasks.len(), 100);
        assert_eq!(restored.get(182_000).tasks[0].memory, 182_000);
        assert_eq!(h.get(182_000).tasks.len(), 64);
        drop(restored);
        // The 91 s list now has a single owner. Its storage can move to 364 s.
        let free_short = h.get(91_000).tasks.as_ptr();
        h.push(make(455_000, sampler.take(100)), None);
        assert_eq!(h.get(364_000).tasks.as_ptr(), free_short);
        assert_eq!(h.get(364_000).tasks[0].memory, 364_000);
    }

    #[test]
    fn process_buffer_limits_slack_and_keeps_one_empty_list() {
        let buffer = live::ProcessBuffer::default();
        let large = buffer.take(1024);
        let first = large.as_ptr();
        buffer.recycle(large);
        buffer.recycle(Vec::with_capacity(512));
        let returned = buffer.take(1000);
        assert_eq!(returned.as_ptr(), first);
        assert!(returned.is_empty());
        buffer.recycle(returned);
        assert_eq!(buffer.take(12).capacity(), 64);
        assert_eq!(buffer.take(0).capacity(), 0);
    }

    #[test]
    fn archive_retains_top_five_and_distinguishes_reused_pid() {
        let mut h = History::new(500);
        for ms in (0..=95_000).step_by(500) {
            let high = (1000..=3000).contains(&ms);
            let mut s = sample(ms, if high { 94. } else { 21. });
            s.tasks = (1..=100)
                .map(|id| {
                    task(
                        id,
                        id as f32,
                        id as u64 * 10_000 + if high { 1000 - id as u64 } else { 0 },
                    )
                })
                .collect();
            if high {
                s.tasks[0].key.1 = 2;
            }
            h.push(Arc::new(s), None);
        }
        assert!(h.get(3000).archived);
        assert!(h.get(3000).find((2, 1)).is_none());
        let dir = tempfile::tempdir().unwrap();
        let path = archive::Recording::capture(&h).save(dir.path()).unwrap();
        let reloaded = archive::Recording::load(&path).unwrap().into_history();
        let e = &reloaded.evidence[&(3000, 1)];
        assert_eq!((e.started, e.exited), (1, 1));
        // A newcomer has an absolute reading, not a change from the old PID.
        assert_eq!(e.newcomer.as_ref().unwrap().1, 10_999.);
        assert_eq!(e.rows.len(), 5);
        assert_eq!(e.rows[0].key, (2, 1));
        assert_eq!(e.rows[4].delta, 994.);
        h.span = 60_000;
        h.trim();
        assert!(h.evidence.is_empty());
        assert!(h.events.is_empty());
    }

    #[test]
    fn exiting_the_window_clears_only_hover_and_never_confirms() {
        let mut a = app();
        let _ = a.update(Msg::Reading(spike(500, false)));
        a.recorder = true;
        a.select(Some((10, 1)));
        a.request_end();
        assert_eq!(a.ending.stage, end::Stage::Confirm);
        let _ = a.update(Msg::Move(a.strip().center()));
        assert!(a.end_target().is_none());
        let (_, msg) = canvas::Program::update(
            &a,
            &mut (),
            canvas::Event::Mouse(mouse::Event::CursorLeft),
            Rect::with_size(a.viewport),
            mouse::Cursor::Unavailable,
        );
        let _ = a.update(msg.unwrap());
        assert_eq!(a.end_target(), Some((10, 1)));
        assert_eq!(a.ending.stage, end::Stage::Idle);
        a.seek(500);
        let _ = a.update(Msg::Leave);
        assert!(a.hold.is_some() && a.end_target().is_none());
    }

    #[test]
    fn reports_freeze_the_preview_and_only_save_on_request() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = app();
        a.path = Some(dir.path().join("test.dashboard.json"));
        let key = |s: &'static str| Msg::Key(keyboard::Key::Character(s.into()));
        for ms in (0..=3500).step_by(500) {
            let _ = a.update(Msg::Reading(spike(ms, ms >= 1000)));
        }
        let _ = a.update(key("["));
        let _ = a.update(key("["));
        let button = tools::export_button(a.processes());
        let _ = a.update(Msg::Down(button.center()));
        let _ = a.update(Msg::Down(button.center()));
        assert!(matches!(a.tool, Some(tools::Tool::Report(_))));
        assert!(!dir.path().join("reports").exists());
        let _ = a.update(key("?"));
        assert!(matches!(a.tool, Some(tools::Tool::Help(_))));
        assert!(a.tool_pointer(p(a.size().width - 30., 30.)));
        let _ = a.update(Msg::Key(keyboard::Key::Named(Named::Escape)));
        assert!(matches!(a.tool, Some(tools::Tool::Report(_))));
        let _ = a.update(key("k"));
        assert_eq!(a.ending.stage, end::Stage::Idle);
        let _ = a.update(Msg::Reading(spike(1_000_000, false)));
        assert!(a.drawer().is_none());
        let _ = a.update(Msg::Key(keyboard::Key::Named(Named::Enter)));
        let reports = dir.path().join("reports");
        let path = reports.read_dir().unwrap().next().unwrap().unwrap().path();
        let data: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(data["marker_ms"], 3000);
        assert_eq!(data["processes"][0]["delta"], 38.);
        assert!(data["processes"][0]["name"].is_null());
        let _ = a.update(key("n"));
        let _ = a.update(Msg::Key(keyboard::Key::Named(Named::Enter)));
        assert_eq!(reports.read_dir().unwrap().count(), 2);
        let _ = a.update(Msg::Key(keyboard::Key::Named(Named::Escape)));
        assert!(a.tool.is_none());
    }

    #[test]
    fn help_takes_precedence_over_drawer_and_never_captures_the_filter() {
        let mut a = app();
        for ms in (0..=3500).step_by(500) {
            let _ = a.update(Msg::Reading(spike(ms, ms >= 1000)));
        }
        let key = |s: &'static str| Msg::Key(keyboard::Key::Character(s.into()));
        let _ = a.update(key("["));
        let help = tools::keypress(
            keyboard::Key::Character("/".into()),
            keyboard::Modifiers::SHIFT,
        )
        .unwrap();
        let _ = a.update(help);
        assert!(matches!(a.tool, Some(tools::Tool::Help(_))));
        let _ = a.update(Msg::Key(keyboard::Key::Named(Named::Escape)));
        assert!(a.tool.is_none() && a.drawer().is_some());
        let _ = a.update(key("x"));
        assert!(matches!(a.tool, Some(tools::Tool::Report(_))));
        let _ = a.update(key("m"));
        assert!(a.tool.is_none() && a.mini);
        let _ = a.update(key("?"));
        assert!(a.tool.is_none());
        let _ = a.update(key("m"));
        let _ = a.update(key("/"));
        let _ = a.update(key("?"));
        assert_eq!(a.filter.as_deref(), Some("?"));
        let _ = a.update(Msg::Key(keyboard::Key::Named(Named::Escape)));
        let _ = a.update(key("?"));
        let _ = a.update(key("e"));
        assert!(a.edit && a.tool.is_none());
    }

    #[test]
    fn replay_is_offline_until_explicit_exit_and_a_fresh_live_reading() {
        let key = |s: &'static str| Msg::Key(keyboard::Key::Character(s.into()));
        let mut a = app();
        let _ = a.update(Msg::Reading(spike(100, false)));
        a.select(Some((10, 1)));
        a.request_end();
        assert_eq!(a.ending.stage, end::Stage::Confirm);
        let mut h = History::new(500);
        for ms in (0..=15000).step_by(500) {
            h.push(spike(ms, ms >= 1000), None);
        }
        assert!(h.active[0]);
        let recording = archive::Recording::capture(&h);
        let path = std::path::Path::new("sample.rusttop");
        a.enter_archive(path, recording.clone(), false);
        assert!(iced::advanced::subscription::into_recipes(a.sampling()).is_empty());
        assert!(a.recorder && a.selected.is_none());
        assert_eq!(a.ending.stage, end::Stage::Idle);
        assert_eq!(a.log.active, [false; 2]);
        a.select(Some((10, 1)));
        for msg in [
            key("k"),
            Msg::Key(keyboard::Key::Named(Named::Delete)),
            Msg::Key(keyboard::Key::Named(Named::Space)),
            Msg::Reading(spike(16000, true)),
        ] {
            let _ = a.update(msg);
            assert!(a.end_target().is_none());
            assert_eq!(a.ending.stage, end::Stage::Idle);
        }
        assert_eq!(a.log.last(), 15000);
        let _ = a.update(key("["));
        assert!(a.drawer().is_some());
        a.enter_archive(path, recording.clone(), false);
        let _ = a.update(key("l"));
        assert!(a.replay.is_none() && a.selected.is_none() && !a.recorder);
        assert_eq!(a.log.last(), 100);
        a.select(Some((10, 1)));
        let _ = a.update(Msg::Reading(spike(100, false)));
        assert!(a.end_target().is_none());
        let ms = a.resume_after.unwrap().max(500);
        let _ = a.update(Msg::Reading(spike(ms, false)));
        assert!(a.log.get(ms).gap_before);
        assert_eq!(a.end_target(), Some((10, 1)));

        a.enter_archive(path, recording, true);
        let _ = a.update(key("["));
        let _ = a.update(key("l"));
        assert!(a.replay.is_some() && a.hold.is_none() && a.end_target().is_none());
        assert!(iced::advanced::subscription::into_recipes(a.sampling()).is_empty());
        assert!(Cli::try_parse_from(["rust_top", "--replay", "sample.rusttop", "--api"]).is_err());
    }

    #[test]
    fn early_compare_is_safe_and_replay_never_persists_archive_duration() {
        let mut a = app();
        let _ = a.update(Msg::Key(keyboard::Key::Character("d".into())));
        a.mark_time();
        a.compare_time();
        assert!(a.anchor.is_none() && a.tool.is_none());
        let dir = tempfile::tempdir().unwrap();
        a.path = Some(dir.path().join("prefs.json"));
        a.log.span = history::WINDOWS[2];
        a.split = MAX_SPLIT;
        a.dirty = Some(Instant::now());
        let mut h = History::new(500);
        h.push(spike(0, false), None);
        let fixture = archive::Recording::capture(&h);
        let path = dir.path().join("recording.rusttop");
        a.enter_archive(&path, fixture.clone(), false);
        a.save();
        let saved = Preferences::read(a.path.as_ref());
        assert_eq!((saved.span, saved.split), (history::WINDOWS[2], MAX_SPLIT));
        let mut offline = app();
        offline.path = Some(dir.path().join("offline.json"));
        offline.enter_archive(&path, fixture, true);
        offline.dirty = Some(Instant::now());
        offline.save();
        assert!(!offline.path.as_ref().unwrap().exists());
    }

    #[test]
    fn comparison_uses_selected_samples_and_expires_with_the_window() {
        let key = |s: &'static str| Msg::Key(keyboard::Key::Character(s.into()));
        let mut a = app();
        for ms in [0, 500, 1000] {
            let _ = a.update(Msg::Reading(spike(ms, ms > 0)));
        }
        a.seek(0);
        let _ = a.update(key("b"));
        a.seek(1000);
        let _ = a.update(key("d"));
        let _ = a.update(key("2"));
        let Some(tools::Tool::Compare(pair)) = &a.tool else {
            panic!()
        };
        assert_eq!((pair.a.ms, pair.b.ms), (0, 1000));
        assert_eq!(pair.rows, vec![((11, 1), 1000., 4000.)]);
        let _ = a.update(Msg::Reading(spike(910000, false)));
        assert!(a.anchor.is_none());
        let Some(tools::Tool::Compare(pair)) = &a.tool else {
            panic!()
        };
        assert_eq!((pair.a.ms, pair.b.ms), (0, 1000));
        let _ = a.update(Msg::Key(keyboard::Key::Named(Named::Escape)));
        assert!(a.tool.is_none());
        let _ = a.update(key("d"));
        assert!(a.end_target().is_none());
    }

    #[test]
    fn dismissed_or_failed_open_cannot_replace_the_session() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = app();
        a.path = Some(dir.path().join("example.dashboard.json"));
        let _ = a.update(Msg::Reading(spike(0, false)));
        let recording = archive::Recording::capture(&a.log);
        let path = recording.save(&a.data_dir("recordings")).unwrap();
        a.library_open();
        let _ = a.update(Msg::Key(keyboard::Key::Named(Named::Enter)));
        let _ = a.update(Msg::Key(keyboard::Key::Named(Named::Escape)));
        a.library_open();
        a.file_done(Ok(library::Completed::Opened(path, Arc::new(recording))));
        assert!(a.replay.is_none());
        a.file_done(Err("bad data".into()));
        assert!(matches!(a.tool, Some(tools::Tool::Library)) && a.replay.is_none());
        let _ = a.update(Msg::Reading(spike(500, false)));
        assert_eq!(a.log.last(), 500);
    }

    #[test]
    fn keyboard_and_click_reach_both_markers_and_block_actions_in_history() {
        let mut a = app();
        for ms in (0..=3500).step_by(500) {
            let _ = a.update(Msg::Reading(spike(ms, ms >= 1000)));
        }
        let key = |s: &'static str| Msg::Key(keyboard::Key::Character(s.into()));
        let _ = a.update(key("["));
        assert_eq!(a.drawer().unwrap().kind, 1);
        let _ = a.update(key("["));
        assert_eq!(a.drawer().unwrap().kind, 0);
        let _ = a.update(Msg::Key(keyboard::Key::Named(Named::ArrowDown)));
        assert_eq!(a.selected, Some((10, 1)));
        let _ = a.update(key("k"));
        assert_eq!(a.ending.stage, end::Stage::Idle);
        let _ = a.update(key("]"));
        assert_eq!(a.drawer().unwrap().kind, 1);
        let _ = a.update(Msg::Key(keyboard::Key::Named(Named::Escape)));
        assert!(a.drawer().is_none());
        assert!(a.end_target().is_none());
        let _ = a.update(key("l"));
        assert_eq!(a.end_target(), a.selected);
        let b = a.strip();
        let q = p(b.x + b.width * 3000. / 3500., b.center_y());
        assert_eq!(a.snapshot(Some(q)).at, 3500); // Live suppresses the stationary pointer.
        let _ = a.update(Msg::Move(q));
        assert_eq!(a.snapshot(Some(q)).at, 3000);
        let _ = a.update(key("k"));
        assert_eq!(a.ending.stage, end::Stage::Idle);
        assert!(a.drawer().is_none());
        for i in 0..2 {
            let _ = a.update(Msg::Down(q));
            let _ = a.update(Msg::Up(Some(q)));
            assert_eq!(a.drawer().unwrap().kind, i);
        }
        let _ = a.update(Msg::Toggle);
        assert!(a.drawer().is_none());
        let _ = a.update(Msg::Toggle);
        let _ = a.update(key("l"));
        let _ = a.update(Msg::Pause);
        assert!(a.end_target().is_none());
    }
}

mod inspector_flow {
    use super::*;
    use iced::keyboard::key::Named;
    use live::Process;

    fn process(pid: u32, started: u64, parent: Option<Key>, cpu: f32) -> Process {
        Process {
            container: None,
            key: (pid, started),
            parent,
            name: format!("Worker {pid}").into(),
            cpu,
            memory: pid as u64 * 2048,
            status: sysinfo::ProcessStatus::Run,
            io: Some([0, 1024]),
            net: None,
        }
    }
    fn reading(ms: u64, tasks: Vec<Process>) -> Arc<Sample> {
        Arc::new(Sample {
            ms,
            time: "11:20:05".into(),
            threads: vec![15.; 4],
            tasks,
            ..Default::default()
        })
    }
    fn family(ms: u64) -> Arc<Sample> {
        reading(
            ms,
            vec![
                process(10, 1, None, 8.),
                process(11, 2, Some((10, 1)), 24.),
                process(12, 2, Some((11, 2)), 8.),
                process(13, 3, None, 12.),
            ],
        )
    }
    fn key(a: &mut App, s: &'static str) {
        let _ = a.update(Msg::Key(keyboard::Key::Character(s.into())));
    }
    fn named(a: &mut App, n: Named) {
        let _ = a.update(Msg::Key(keyboard::Key::Named(n)));
    }
    fn send(a: &mut App, s: Arc<Sample>) {
        let _ = a.update(Msg::Reading(s));
    }

    #[test]
    fn container_headers_expand_to_individual_identities_only() {
        let mut s = (*family(500)).clone();
        s.tasks[0].container = Some(12);
        s.tasks[1].container = Some(12);
        s.tasks[1].io = None;
        s.tasks[2].container = Some(9);
        let r = families::containers(&s, 0, Some((0, 12)));
        assert_eq!(r.len(), 4);
        assert_eq!(
            (r[0].name.as_ref(), r[0].members, r[0].value),
            ("Container 12", 2, Some(8.))
        );
        assert_eq!(r[1].key, (11, 2));
        assert!(r[1].indented && !r[1].group());
        assert!(r[3].group() && r[3].members == 1);
        assert!(families::containers(&s, 2, None).iter().any(|r| r.partial));
        let mut a = app();
        send(&mut a, Arc::new(s));
        key(&mut a, "g");
        key(&mut a, "h");
        named(&mut a, Named::Enter);
        key(&mut a, "k");
        assert!(a.end_target().is_none());
        named(&mut a, Named::ArrowDown);
        named(&mut a, Named::Enter);
        key(&mut a, "v");
        assert!(a.watches.get((11, 2)).is_some());
        assert!(a.watches.get((0, 12)).is_none());
        named(&mut a, Named::Enter);
        assert_eq!(a.selected, Some((11, 2)));
    }

    #[test]
    fn verifies_parent_chain_and_tree_totals_across_restarts() {
        let s = family(500);
        let r = families::ranked(&s, 0, true, Some((10, 1)));
        assert_eq!(r.len(), 5);
        assert_eq!(
            (r[0].key, r[0].members, r[0].value),
            ((10, 1), 3, Some(10.))
        );
        assert!(r[1..=3].iter().all(|r| r.indented && !r.group()));
        assert_eq!(r[1].key, (10, 1));
        let ram = families::ranked(&s, 1, true, None);
        assert_eq!(ram[0].value, Some(33. * 2048.));
        let mut changed = (*s).clone();
        changed.tasks[0].key.1 = 4;
        assert!(families::parent(&changed, &changed.tasks[1]).is_none());
        assert_eq!(families::ranked(&changed, 0, true, None).len(), 3);
        for bad in [(11, 1), (10, 3), (10, 0), (0, 1)] {
            assert!(families::parent_key((11, 2), bad).is_none());
        }
        assert!(families::parent_key((11, 0), (10, 1)).is_none());
        let malformed = reading(
            10,
            vec![
                process(10, 1, Some((11, 1)), 3.),
                process(11, 1, Some((10, 1)), 4.),
            ],
        );
        assert_eq!(families::ranked(&malformed, 0, true, None).len(), 2);
        let mut shell = process(100, 1, None, 18.);
        shell.name = "Hyprland".into();
        let desktop = reading(
            10,
            vec![
                shell,
                process(101, 2, Some((100, 1)), 5.),
                process(102, 2, Some((100, 1)), 7.),
            ],
        );
        assert_eq!(families::ranked(&desktop, 0, true, None).len(), 3);
        let system = reading(
            10,
            vec![process(1, 1, None, 3.), process(11, 1, Some((1, 1)), 4.)],
        );
        assert_eq!(families::ranked(&system, 0, true, None).len(), 2);
    }

    #[test]
    fn io_ranking_never_turns_missing_rates_into_zero() {
        let mut s = (*family(1000)).clone();
        s.tasks[0].io = None;
        s.tasks[1].io = Some([1000, 3000]);
        s.tasks[2].io = Some([0, 0]);
        let rows = families::ranked(&s, 2, false, None);
        assert_eq!(rows.len(), 3);
        assert_eq!((rows[0].key, rows[0].value), ((11, 2), Some(4000.)));
        assert_eq!(rows[2].value, Some(0.));
        let groups = families::ranked(&s, 2, true, None);
        assert!(groups[0].partial);
        assert_eq!(groups[0].value, Some(4000.));
        assert!(families::ranked(&s, 3, true, None).is_empty());
        s.tasks[2].net = Some([3, 4]);
        let rows = families::ranked(&s, 3, false, None);
        assert_eq!(
            (rows.len(), rows[0].key, rows[0].value),
            (1, (12, 2), Some(7.))
        );
    }

    #[test]
    fn inspector_tracks_exit_and_reuse_without_switching_the_watch() {
        let mut a = app();
        send(&mut a, family(500));
        a.select(Some((11, 2)));
        let button = a.inspector_button().unwrap();
        let _ = a.update(Msg::Down(button.center()));
        key(&mut a, "v");
        let mut s = (*family(1000)).clone();
        s.tasks[1].cpu = 40.;
        s.tasks[1].memory = 1_000_000;
        s.tasks[1].io = None;
        send(&mut a, Arc::new(s));
        send(&mut a, reading(1500, vec![]));
        let w = a.watches.get((11, 2)).unwrap();
        assert_eq!(w.state(a.log.get(1500)), "No longer listed");
        assert_eq!(w.first.cpu, 6.);
        assert_eq!(w.last.cpu, 10.);
        assert_eq!(w.last.values()[2], None);
        assert_eq!(w.last.parent.as_ref().unwrap().0, (10, 1));
        send(&mut a, reading(1_000_000, vec![process(11, 9, None, 99.)]));
        assert_eq!(a.log.data.len(), 1);
        let w = a.watches.get((11, 2)).unwrap();
        assert_eq!(w.state(a.log.get(a.held())), "PID reused");
        assert_eq!(w.last.task.memory, 1_000_000);
        assert_eq!((w.first.ms, w.last.ms), (500, 1000));
        let pinned = watch::Track::at(&a.log, w.key(), a.held(), Some(w), None).unwrap();
        assert_eq!(pinned.last.cpu, 10.);
        assert!(!pinned.partial);
        let prior = reading(250, vec![process(11, 1, None, 12.)]);
        assert_eq!(pinned.state(&prior), "Before watch");
        let mut returning = pinned.clone();
        returning.update(&family(1_001_000));
        assert!(returning.partial);
        key(&mut a, "w");
        named(&mut a, Named::Enter);
        key(&mut a, "k");
        assert_eq!(a.ending.stage, end::Stage::Idle);
        named(&mut a, Named::Enter);
        assert_eq!(a.selected, Some((11, 2)));
        key(&mut a, "k");
        assert_eq!(a.ending.stage, end::Stage::Idle);
    }

    #[test]
    fn groups_never_target_multiple_processes_or_confirm_actions() {
        let mut a = app();
        send(&mut a, family(0));
        a.select(Some((10, 1)));
        key(&mut a, "k");
        assert_eq!(a.ending.stage, end::Stage::Confirm);
        key(&mut a, "g");
        assert_eq!(a.ending.stage, end::Stage::Idle);
        assert!(a.end_target().is_none());
        named(&mut a, Named::Enter);
        named(&mut a, Named::ArrowDown);
        named(&mut a, Named::ArrowDown);
        named(&mut a, Named::Enter);
        named(&mut a, Named::Delete);
        assert!(a.end_target().is_none());
        key(&mut a, "v");
        assert!(a.watches.get((11, 2)).is_some());
        named(&mut a, Named::Enter);
        assert_eq!(a.end_target(), Some((11, 2)));
        assert_eq!(a.ending.stage, end::Stage::Idle);
        key(&mut a, "k");
        assert_eq!(a.ending.stage, end::Stage::Confirm);
        named(&mut a, Named::Escape);
    }

    #[test]
    fn watchlist_is_bounded_and_separate_from_a_recording() {
        let mut a = app();
        send(
            &mut a,
            reading(
                0,
                (1..=12)
                    .map(|i| process(i, if i == 1 { 0 } else { 1 }, None, 2.))
                    .collect(),
            ),
        );
        for task in &a.log.get(0).tasks {
            let t = watch::Track::at(&a.log, task.key, 0, None, None).unwrap();
            a.watches.toggle(&t);
        }
        assert_eq!(a.watches.0.len(), watch::LIMIT);
        assert!(a.watches.get((1, 0)).is_none());
        let source = archive::Recording::capture(&a.log);
        a.enter_archive(std::path::Path::new("test.rusttop"), source, false);
        assert!(a.watches.0.is_empty());
        a.select(Some((10, 1)));
        key(&mut a, "i");
        key(&mut a, "v");
        assert!(a.watches.get((10, 1)).is_some());
        assert!(a.end_target().is_none());
        key(&mut a, "l");
        assert_eq!(a.watches.0.len(), watch::LIMIT);
        assert!(a.watches.get((10, 1)).is_none());
        assert!(a.selected.is_none());
    }

    #[test]
    fn inspector_honors_marker_and_history_gaps_without_future_readings() {
        let mut h = History::new(500);
        for ms in [0, 500, 1000, 3000, 3500] {
            h.push(
                reading(ms, vec![process(20, 30, None, ms as f32 / 100.)]),
                None,
            );
        }
        let now = watch::Track::at(&h, (20, 30), 3500, None, Some(500)).unwrap();
        assert!(now.partial);
        assert_eq!((now.first.ms, now.last.ms), (500, 3500));
        let earlier = watch::Track::at(&h, (20, 30), 1000, Some(&now), None).unwrap();
        assert!(!earlier.partial);
        assert_eq!((earlier.first.ms, earlier.last.ms), (500, 1000));
        let path = tempfile::tempdir().unwrap();
        h.push(family(4000), None);
        let file = archive::Recording::capture(&h).save(path.path()).unwrap();
        let saved = archive::Recording::load(&file).unwrap().into_history();
        let s = saved.get(4000);
        assert_eq!(families::parent(s, &s.tasks[1]).unwrap().key, (10, 1));
    }
}

mod desktop_use {
    use super::*;
    use crate::desktop::Notice;
    use iced_winit::runtime::task::into_stream;

    fn press(a: &mut App, key: &'static str) {
        let _ = a.update(Msg::Key(keyboard::Key::Character(key.into())));
    }

    // Count the actual OS dispatch requests without running their futures.
    fn delivered(a: &mut App, ms: u64, cpu: f32, ram: f32) -> bool {
        let mut s = sample(ms, cpu);
        s.ram = ram;
        into_stream(a.update(Msg::Reading(Arc::new(s)))).is_some()
    }

    #[test]
    fn notifications_are_one_per_sustained_episode_and_coalesce() {
        assert_eq!(
            Notice::rising([false, false], [true, true], [92., 96.]),
            Some(Notice {
                cpu: Some(92.),
                ram: Some(96.)
            })
        );
        assert_eq!(
            Notice::rising([true, false], [true, true], [99., 94.]),
            Some(Notice {
                cpu: None,
                ram: Some(94.)
            })
        );
        assert_eq!(
            Notice::rising([false; 2], [true; 2], [f32::NAN, f32::INFINITY]),
            None
        );
        let mut a = app();
        assert!(!a.notifying() && !a.options.tray);
        a.log.alerts.min_duration_seconds = 3;
        for ms in (0..=4000).step_by(500) {
            assert!(!delivered(&mut a, ms, 96., 96.));
        }
        a.log.alerts.desktop_notifications = true;
        assert!(!delivered(&mut a, 4500, 96., 96.)); // no catch-up
        assert!(!delivered(&mut a, 5000, 20., 20.));
        for ms in (5500..=10_000).step_by(500) {
            assert_eq!(delivered(&mut a, ms, 96., 96.), ms == 8500);
        }
        assert!(!delivered(&mut a, 10_000, 20., 20.)); // duplicate
        assert!(!delivered(&mut a, 10_500, 96., 20.));
        for ms in (11_000..=15_000).step_by(500) {
            assert_eq!(delivered(&mut a, ms, 96., 96.), ms == 14_000);
        }
        a.log.alerts.min_duration_seconds = 0;
        assert!(delivered(&mut a, 19_000, 96., 96.)); // gap
        assert!(!delivered(&mut a, 19_500, 96., 96.));
        let _ = a.update(Msg::Pause);
        assert!(!delivered(&mut a, 20_000, 96., 96.));
        let _ = a.update(Msg::Pause);
        assert!(delivered(&mut a, 20_500, 96., 96.));
    }

    #[test]
    fn snooze_and_replay_do_not_queue_old_alerts() {
        let mut a = app();
        a.log.alerts.min_duration_seconds = 0;
        assert!(!delivered(&mut a, 0, 10., 10.));
        press(&mut a, ",");
        press(&mut a, "n");
        press(&mut a, "z");
        assert!(a.notifying() && a.companion.muted());
        assert!(!delivered(&mut a, 500, 96., 96.));
        a.companion.snooze = Some(Instant::now());
        assert!(!delivered(&mut a, 1000, 96., 96.));
        assert!(!delivered(&mut a, 1500, 10., 10.));
        assert!(delivered(&mut a, 2000, 96., 96.));
        press(&mut a, "z");
        press(&mut a, "z");
        assert!(!a.companion.muted());
        assert!(!delivered(&mut a, 2500, 96., 96.));
        press(&mut a, ",");
        a.seek(0);
        assert!(!delivered(&mut a, 3000, 20., 20.));
        assert!(!delivered(&mut a, 3500, 95., 95.));
        a.return_live();
        assert!(!delivered(&mut a, 4000, 95., 95.));
        let rec = archive::Recording::capture(&a.log);
        a.enter_archive(std::path::Path::new("fixture"), rec, true);
        a.options.tray = true;
        let _ = a.update(Msg::Check);
        assert!(!a.notifying() && a.companion.tray.is_none());
        assert!(!delivered(&mut a, 6000, 96., 96.));
        assert_eq!(a.log.last(), 4000);
        press(&mut a, ",");
        press(&mut a, "n");
        press(&mut a, "p");
        assert_eq!(a.options.notifications, Some(true));
        assert!(a.companion.tray.is_none());
    }

    #[test]
    fn disabled_alerts_and_missing_desktop_services_leave_the_window_usable() {
        let mut a = app();
        a.options.tray = true;
        a.companion.tray_failed = true;
        a.log.alerts.enabled = false;
        a.log.alerts.desktop_notifications = true;
        a.log.alerts.min_duration_seconds = 0;
        for ms in (0..=3000).step_by(500) {
            assert!(!delivered(&mut a, ms, 96., 96.));
        }
        assert!(!a.log.events.is_empty());
        assert!(a.log.get(3000).battery.is_none());
        let _ = a.update(Msg::Check);
        assert!(a.companion.tray.is_none());
        assert!(into_stream(a.update(Msg::Tray(crate::desktop::Action::Quit))).is_none());
        press(&mut a, ",");
        press(&mut a, "n");
        assert!(!a.notifying());
        press(&mut a, "p");
        assert!(!a.options.tray && !a.companion.tray_failed);
        let _ = a.update(Msg::Delivered(Some(false)));
        assert!(a.companion.delivery_failed);
        press(&mut a, "m");
        assert!(a.mini && a.tool.is_none());
    }

    #[test]
    fn original_palette_is_unchanged_and_scoped_to_one_frame() {
        use settings::{ink, Palette::*};
        assert_eq!(Preferences::default().options.palette, Original);
        for col in [0x191b1e, BACKDROP, WH, MUT, DIM, RED, GN, OR, CY, PU] {
            assert_eq!(ink(col), col);
        }
        {
            let _blue = BlueGold.activate();
            assert_eq!(Load::between(0., 0., 1.).color, 0x76c9f6);
            assert_eq!(Load::between(98., 98., 1.).color, 0xf0a6d4);
            assert!(settings::annotate());
            {
                let _contrast = Contrast.activate();
                assert_eq!(ink(WH), 0xffffff);
                assert_eq!(ink(DIM), 0xd5dadd);
            }
            assert_eq!(ink(RED), 0xf0a6d4);
        }
        assert_eq!(ink(RED), RED);
        assert!(!settings::annotate());
    }

    #[test]
    fn saved_layouts_restore_only_valid_permutations_and_survive_old_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.dashboard.json");
        std::fs::write(&path, br#"{"motion":false,"split":248}"#).unwrap();
        let old = Preferences::read(Some(&path));
        assert!(!old.motion && !old.options.tray && old.options.notifications.is_none());
        let mut a = app();
        a.path = Some(path.clone());
        assert!(!delivered(&mut a, 0, 5., 5.));
        a.ending.stage = end::Stage::Confirm;
        press(&mut a, "?");
        let q = p(a.processes().x + a.processes().width - 180., TOP + 25.);
        assert!(a.tool_pointer(q));
        let _ = a.update(Msg::Down(q));
        assert_eq!(a.ending.stage, end::Stage::Idle);
        assert!(matches!(a.tool, Some(tools::Tool::Preferences(_))));
        a.split = MAX_SPLIT;
        a.tiles.swap(0, 2);
        a.cards.swap(1, 2);
        press(&mut a, "c");
        press(&mut a, "s");
        press(&mut a, "2");
        let saved = Preferences::read(Some(&path));
        assert_eq!(saved.options.palette, settings::Palette::Contrast);
        let mut b = app();
        b.options = saved.options;
        assert!(!delivered(&mut b, 0, 3., 5.));
        press(&mut b, ",");
        press(&mut b, "2");
        assert_eq!((b.split, b.tiles, b.cards), (a.split, a.tiles, a.cards));
        let mut broken: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        broken["options"]["layouts"][1]["tiles"][0] = 25.into();
        std::fs::write(&path, serde_json::to_vec(&broken).unwrap()).unwrap();
        b.options = Preferences::read(Some(&path)).options;
        b.split = SPLIT;
        press(&mut b, "2");
        assert_eq!(b.split, SPLIT);
        assert_eq!(b.options.palette, settings::Palette::Contrast);
        b.path = Some(dir.path().join("missing").join("prefs.json"));
        press(&mut b, "a");
        assert!(b.save_failed);
    }
}

mod devices {
    use super::*;
    fn twin(ms: u64, a: Option<f32>, b: Option<f32>) -> Arc<Sample> {
        let gpu = |id: &str, busy| live::Gpu {
            id: id.into(),
            name: "Twin".into(),
            busy,
            ..Default::default()
        };
        Arc::new(Sample {
            gpu: gpu("pci:a", a),
            other_gpus: vec![gpu("pci:b", b)],
            ..sample(ms, 12.)
        })
    }

    #[test]
    fn switching_devices_keeps_averages_masks_and_overview_on_the_same_identity() {
        let mut a = app();
        for ms in (0..=10_000).step_by(500) {
            let mut reading = twin(ms, Some(15.), Some(92.));
            if ms == 5000 {
                let s = Arc::make_mut(&mut reading);
                std::mem::swap(&mut s.gpu, &mut s.other_gpus[0]);
            }
            let _ = a.update(Msg::Reading(reading));
        }
        assert_eq!(a.log.devices.selected, "pci:a");
        assert_eq!(a.log.mean(10_000, 2, 10_000), Some(15.));
        assert_eq!(a.log.events, [(2000, 2)]);
        assert!(!a.log.high(2000, 2));
        let _ = a.update(Msg::Key(keyboard::Key::Character("3".into())));
        let q = a.device_button().unwrap().center();
        let _ = a.update(Msg::Down(q));
        assert_eq!(a.log.devices.selected, "pci:b");
        assert_eq!(a.log.mean(10_000, 2, 10_000), Some(92.));
        assert!(a.log.high(5000, 2) && a.log.high(5500, 2));
        let mut points = vec![];
        a.log
            .overview
            .trace(2, a.log.max_gap, |_, v, _| points.push(v));
        assert!(!points.is_empty() && points.iter().all(|&v| v == 92.));
        let temp = tempfile::tempdir().unwrap();
        let path = archive::Recording::capture(&a.log)
            .save(temp.path())
            .unwrap();
        a.enter_archive(&path, archive::Recording::load(&path).unwrap(), true);
        assert_eq!(a.log.devices.selected, "pci:b");
        let _ = a.update(Msg::Key(keyboard::Key::Character("u".into())));
        assert_eq!(a.log.devices.selected, "pci:a");
        a.event(false);
        assert_eq!(a.log.devices.selected, "pci:b");
        assert!(a.log.high(a.held(), 2) && a.end_target().is_none());
    }

    #[test]
    fn high_load_cannot_move_between_cards_or_continue_through_missing_samples() {
        let mut h = History::new(500);
        for ms in (0..=4000).step_by(500) {
            h.push(
                twin(
                    ms,
                    (ms < 1500).then_some(91.),
                    (ms >= 1500 && ms != 3000).then_some(99.),
                ),
                None,
            );
        }
        assert!(h.events.is_empty());
        h.switch_device(4000, 1);
        let mut missing = twin(4500, Some(45.), None);
        Arc::make_mut(&mut missing).other_gpus.clear();
        h.push(missing, None);
        assert_eq!(h.metric(h.get(4500), 2), None);
        assert!(!h.high(4500, 2));
        assert_eq!(h.gpu(h.get(4500)).temp, None);
        for ms in (5000..=7000).step_by(500) {
            h.push(twin(ms, Some(90.), Some(90.)), None);
        }
        assert_eq!(h.events, [(7000, 2)]);
        assert_eq!(h.event_adapters(7000, 2), 3);
        let mut duplicate = twin(8000, None, None);
        Arc::make_mut(&mut duplicate).other_gpus[0].id = "pci:a".into();
        h.push(duplicate, None);
        assert!(archive::Recording::capture(&h)
            .save(tempfile::tempdir().unwrap().path())
            .is_err());
    }
}

mod accessibility {
    use super::*;
    use iced::keyboard::{key::Named, Key as K};

    fn filled() -> App {
        let mut a = app();
        let mut s = sample(500, 20.);
        s.tasks = (10..=60)
            .map(|pid| live::Process {
                key: (pid, 3),
                parent: None,
                container: None,
                name: format!("Private{pid}").into(),
                memory: u64::from(pid) * 100,
                cpu: pid as f32,
                io: None,
                net: None,
                status: sysinfo::ProcessStatus::Run,
            })
            .collect();
        s.time = "09:18:26".into();
        s.total = 10 << 30;
        s.used = 2 << 30;
        let _ = a.update(Msg::Reading(Arc::new(s)));
        a.sort_column(1);
        a.desc = true;
        a
    }
    fn press(a: &mut App, key: Named) {
        let _ = a.update(Msg::Key(K::Named(key)));
    }
    fn letter(a: &mut App, text: &'static str) {
        let _ = a.update(Msg::Key(K::Character(text.into())));
    }

    #[test]
    fn keyboard_focus_stays_visible_without_retargeting_a_reused_pid() {
        let mut a = filled();
        press(&mut a, Named::ArrowDown);
        assert_eq!(a.selected, Some((60, 3)));
        press(&mut a, Named::End);
        assert_eq!(a.selected, Some((10, 3)));
        assert_eq!(a.display_rows(a.held()).last(), Some(&0));
        press(&mut a, Named::PageUp);
        assert_eq!(a.selected, Some((10 + a.page() as u32, 3)));
        press(&mut a, Named::PageDown);
        assert_eq!(a.selected, Some((10, 3)));
        let mut changed = a.log.get(a.held()).clone();
        changed.ms += 500;
        changed.tasks[0].cpu = 100.;
        let _ = a.update(Msg::Reading(Arc::new(changed.clone())));
        assert_eq!(a.display_rows(a.held()).first(), Some(&0));
        letter(&mut a, "s");
        assert_eq!(a.sort, 2);
        let desc = a.desc;
        letter(&mut a, "v");
        assert_ne!(a.desc, desc);
        assert_eq!(a.display_rows(a.held()).first(), Some(&0));
        letter(&mut a, "k");
        press(&mut a, Named::ArrowDown);
        assert_eq!(a.ending.stage, end::Stage::Idle);
        assert_eq!(a.selected, Some((11, 3)));
        changed.ms += 500;
        changed.tasks[1].key.1 += 1;
        let _ = a.update(Msg::Reading(Arc::new(changed)));
        letter(&mut a, "k");
        assert_eq!(a.ending.stage, end::Stage::Idle);
        assert_eq!(a.selected, Some((11, 3)));
        press(&mut a, Named::Home);
        assert_eq!(a.selected, Some((10, 3)));
    }

    #[test]
    fn editing_a_filter_never_requests_or_confirms_a_signal() {
        let mut a = filled();
        press(&mut a, Named::Home);
        letter(&mut a, "k");
        assert_eq!(a.ending.stage, end::Stage::Confirm);
        letter(&mut a, "/");
        assert!(a.end_target().is_none());
        for ch in ["2", "9", "k"] {
            letter(&mut a, ch);
        }
        press(&mut a, Named::Delete);
        assert_eq!(a.filter.as_deref(), Some("29"));
        assert_eq!(a.ending.stage, end::Stage::Idle);
        press(&mut a, Named::Enter);
        assert!(a.filter.is_none());
        assert_eq!(a.selected, Some((29, 3)));
        assert_eq!(a.ending.stage, end::Stage::Idle);
        for ch in ["/", "z"] {
            letter(&mut a, ch);
        }
        press(&mut a, Named::Enter);
        assert!(a.filter.is_some());
        press(&mut a, Named::Escape);
        let _ = a.update(Msg::Down(a.search().center()));
        letter(&mut a, "3");
        let _ = a.update(Msg::Down(p(a.processes().x + 80., ROW_TOP + 4.)));
        assert!(a.filter.is_none());
        assert_eq!(a.selected, Some((53, 3)));
        letter(&mut a, "k");
        letter(&mut a, "3");
        press(&mut a, Named::Escape);
        assert_eq!(a.ending.stage, end::Stage::Idle);
    }

    #[test]
    fn keyboard_arrangement_and_help_share_the_existing_canvas() {
        let mut a = filled();
        letter(&mut a, "?");
        press(&mut a, Named::Tab);
        assert!(a.help_more);
        let b = a.processes();
        let q = p(b.x + b.width - 80., b.y + b.height - 26.);
        assert!(a.tool_pointer(q));
        let _ = a.update(Msg::Down(q));
        assert!(!a.help_more);
        press(&mut a, Named::Escape);
        letter(&mut a, "r");
        letter(&mut a, "y");
        assert_eq!(a.log.span, 3_600_000);
        letter(&mut a, "e");
        press(&mut a, Named::Tab);
        press(&mut a, Named::ArrowRight);
        assert_eq!(a.tiles, [1, 0, 2, 3]);
        for _ in 0..3 {
            press(&mut a, Named::Tab);
        }
        press(&mut a, Named::ArrowDown);
        assert_eq!(a.cards, [1, 0, 2]);
        for _ in 0..2 {
            press(&mut a, Named::Tab);
        }
        for _ in 0..20 {
            press(&mut a, Named::ArrowLeft);
        }
        assert_eq!(a.split, MIN_SPLIT);
        assert!(a.hold.is_none());
        press(&mut a, Named::Backspace);
        assert_eq!(
            (a.tiles, a.cards, a.split),
            ([0, 1, 2, 3], [0, 1, 2], SPLIT)
        );
        press(&mut a, Named::Escape);
        assert!(!a.edit);
    }

    #[test]
    fn clipboard_feedback_keeps_the_time_of_the_copied_reading() {
        let mut a = filled();
        press(&mut a, Named::F2);
        let mut later = sample(1500, 30.);
        later.time = "09:18:27".into();
        let _ = a.update(Msg::Reading(Arc::new(later)));
        assert!(a.summary_text().contains("09:18:27"));
        assert_eq!(a.copied.as_ref().unwrap().1, "09:18:26");
        press(&mut a, Named::ArrowDown);
        assert!(a.copied.is_none());
    }

    #[test]
    fn summary_describes_the_held_sample_and_omits_identifiers() {
        let mut a = filled();
        let mut s = sample(1000, 90.);
        s.gpu.busy = None;
        s.gap_before = true;
        s.archived = true;
        let _ = a.update(Msg::Reading(Arc::new(s)));
        let text = a.summary_text();
        assert!(text.contains("load unavailable") && text.contains("partial list"));
        assert!(text.contains("gap before"));
        a.seek(500);
        let held = a.summary_text();
        assert!(held.contains("Held reading") && held.contains("09:18:26"));
        assert!(held.contains("CPU: 20.0%") && held.contains("2.00 of 10.00 GiB"));
        assert!(!held.contains("Private") && !held.contains("PID"));
        press(&mut a, Named::F2);
        assert!(a.copied.is_some());
        assert!(a.end_target().is_none());
        assert!(Cli::try_parse_from(["rust_top", "--api", "--summary"]).is_err());
        assert!(Cli::try_parse_from(["rust_top", "--replay", "file", "--summary"]).is_ok());
    }
}
