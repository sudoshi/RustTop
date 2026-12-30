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
