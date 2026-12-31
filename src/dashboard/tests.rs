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
fn scrolled_selection_follows_identity_across_sort_changes_and_pid_reuse() {
    let mut a = app();
    let mut s = sample(500, 0.);
    s.tasks = (1..=50)
        .map(|pid| live::Process {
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
        assert_eq!(a.ending.stage, Stage::Confirm);
        assert!(target.try_wait().unwrap().is_none());
        a.detail = None;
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
            ((target.id(), 0), Stage::Failed),
            ((0, 0), Stage::Failed),
            ((1, 0), Stage::Failed),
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
