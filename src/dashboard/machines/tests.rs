use super::*;
use crate::config::RustTopConfig;
use clap::Parser;
use controls::{capacity, Action};

fn app(dir: &tempfile::TempDir) -> App {
    let cli = Cli::parse_from(["rust_top"]);
    let runtime = RuntimeOptions::from_config_and_cli(
        RustTopConfig::default(),
        &cli,
        Some(dir.path().join("monitor.toml")),
    );
    App::new(&runtime, &cli)
}
fn key(app: &mut App, key: K) {
    let _ = app.update(Msg::Key(key));
}
fn go(app: &mut App, action: Action) {
    let point = app
        .lan
        .controls(app.size())
        .into_iter()
        .find(|c| c.active && c.action == action)
        .unwrap()
        .area
        .center();
    let _ = app.update(Msg::Down(point));
}
fn row(n: usize) -> Row {
    Row::new(lan::test_machine(n).host, false)
}
fn percent(n: f32) -> Reading {
    Reading {
        cpu: Some(n),
        ..Default::default()
    }
}

#[test]
fn lan_is_opt_in_and_safe_while_waiting_for_the_first_local_reading() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(&dir);
    assert!(!a.lan.open && !a.lan.running);
    key(&mut a, K::Named(Named::F3));
    assert!(a.lan.open && a.lan.browser.is_none());
    assert_eq!(a.lan.rows.len(), 1);
    assert_eq!(a.lan.rows[0].status(Instant::now()), Status::Waiting);
    go(&mut a, Action::Page(Page::Share));
    assert!(!a.lan.running);
    let id = a.lan.state.id.clone();
    let _ = a.update(Msg::Check);
    assert_eq!(a.lan.state.id, id);
    key(&mut a, K::Named(Named::Escape));
    assert_eq!(a.lan.page, Page::Board);
    go(&mut a, Action::Close);
    assert!(!a.lan.open && a.lan.rows.is_empty());
    assert!(!a.lan.profile.as_ref().unwrap().exists());
}

#[test]
fn lan_intercepts_process_actions_and_leaves_recorder_and_replay_local() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(&dir);
    let s = Sample {
        ms: 500,
        threads: vec![25.],
        cpu: 25.,
        ram: 60.,
        total: 1000,
        pressure: Some("normal".into()),
        gpu: live::Gpu {
            busy: Some(0.),
            ..Default::default()
        },
        network: [0, 10],
        interfaces: vec![("local".into(), 0, 10)],
        ..Default::default()
    };
    let _ = a.update(Msg::Reading(Arc::new(s)));
    a.selected = Some((12345, 13));
    a.ending.stage = end::Stage::Confirm;
    key(&mut a, K::Named(Named::F3));
    assert_eq!(a.end_target(), None);
    assert_eq!(a.ending.stage, end::Stage::Idle);
    let r = a.lan.rows[0].latest(Instant::now()).unwrap();
    assert_eq!(
        (r.cpu, r.gpu, r.network, r.pressure),
        (Some(25.), Some(0.), Some([0, 10]), Some(Pressure::Normal))
    );
    key(&mut a, K::Character("k".into()));
    key(&mut a, K::Named(Named::Delete));
    key(&mut a, K::Named(Named::Enter));
    key(&mut a, K::Named(Named::F2));
    assert!(a.copied.is_none());
    assert_eq!(a.ending.stage, end::Stage::Idle);
    key(&mut a, K::Character("t".into()));
    assert!(a.lan.trends);
    assert_eq!(a.log.data.len(), 1);
    key(&mut a, K::Named(Named::F3));
    key(&mut a, K::Character(",".into()));
    key(&mut a, K::Named(Named::F3));
    assert_eq!(a.lan.page, Page::Share);
    go(&mut a, Action::Close);
    let clip = archive::Recording::capture(&a.log);
    a.enter_archive(&dir.path().join("archive"), clip, false);
    key(&mut a, K::Named(Named::F3));
    assert!(!a.lan.open && a.lan.browser.is_none());
}

#[test]
fn fresh_sorted_readings_hide_missing_and_offline_samples_in_both_directions() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(&dir);
    let n = &mut a.lan;
    n.rows = (0..5).map(row).collect();
    let at = Instant::now();
    for (i, pct) in [Some(90.), None, Some(0.), Some(100.), Some(30.)]
        .into_iter()
        .enumerate()
    {
        n.rows[i].record(at, 10, pct.map(percent).unwrap_or_default());
    }
    n.rows[3].failed = 1;
    n.sort = Some(2);
    let values = |v: &Network| {
        v.ordered(at)
            .iter()
            .map(|r| r.latest(at).and_then(|s| s.cpu))
            .collect::<Vec<_>>()
    };
    assert_eq!(values(n), [Some(90.), Some(30.), Some(0.), None, None]);
    n.descending = false;
    assert_eq!(values(n), [Some(0.), Some(30.), Some(90.), None, None]);
    assert_eq!(n.rows[3].status(at), Status::Stale);
    assert_eq!(n.rows[0].status(at + Duration::from_secs(6)), Status::Stale);
    assert_eq!(
        n.rows[0].status(at + Duration::from_secs(16)),
        Status::Offline
    );
    n.rows[0].paused = true;
    assert_eq!(n.rows[0].status(at), Status::Paused);
    assert!(n.rows[0].latest(at).is_none());
}

#[test]
fn trends_bound_memory_and_duplicates_do_not_extend_freshness() {
    let mut r = row(1);
    let at = Instant::now();
    for i in 0..1000 {
        r.record(at + Duration::from_millis(i * 250), i, percent(20.));
    }
    assert_eq!(r.samples.len(), 241);
    let last = r.samples.back().unwrap().0;
    r.record(last + Duration::from_secs(6), 999, percent(95.));
    assert_eq!(r.status(last + Duration::from_secs(6)), Status::Stale);
    r.record(last - Duration::from_millis(10), 1000, percent(95.));
    assert_eq!(r.latest(last), Some(percent(20.)));
    r.update(Ok(None), lan::test_machine(1).addr);
    assert_eq!(r.status(last), Status::Waiting);
}

#[test]
fn delayed_responses_cannot_revive_forgotten_repaired_or_closed_rows() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(&dir);
    let machine = lan::test_machine(1);
    let profile = a.lan.profile.clone().unwrap();
    profile.change(|s| s.remember(machine.clone())).unwrap();
    a.lan.open = true;
    a.lan.refresh();
    let ev = Event::Reading(Box::new(Reply {
        generation: 0,
        id: machine.host.id.clone(),
        grant: machine.grant.id.clone(),
        addr: machine.addr,
        data: Ok(Some(lan::Snapshot {
            version: 1,
            host: machine.host.clone(),
            interval: 2,
            serial: 123,
            age_ms: 20,
            reading: percent(70.),
        })),
    }));
    a.lan.event(ev.clone());
    assert_eq!(a.lan.rows[1].serial, Some(123));
    profile
        .change(|s| s.remember(lan::test_machine(1)))
        .unwrap();
    a.lan.refresh();
    a.lan.event(ev.clone());
    assert_eq!(a.lan.rows[1].serial, None);
    profile.forget(&machine.host.id).unwrap();
    a.lan.refresh();
    a.lan.event(ev.clone());
    assert_eq!(a.lan.rows.len(), 1);
    a.lan.close();
    profile.change(|s| s.remember(machine)).unwrap();
    a.lan.open = true;
    a.lan.refresh();
    a.lan.event(ev);
    assert_eq!(a.lan.rows[1].serial, None);
    assert!(a.log.data.is_empty());
}

#[test]
fn pagination_and_pairing_controls_have_matching_hit_areas() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(&dir);
    a.lan.open = true;
    a.lan.rows = (0..=lan::LIMIT).map(row).collect();
    for size in [FULL, Size::new(1690., 900.), Size::new(1320., 980.)] {
        for page in [Page::Board, Page::Share, Page::Add, Page::Access] {
            a.lan.page = page;
            for c in a.lan.controls(size).iter().filter(|c| c.active) {
                assert_eq!(a.lan.hit(c.area.center(), size), Some(c.action));
                assert!(
                    c.area.x >= 0.
                        && c.area.y >= 0.
                        && c.area.x + c.area.width <= size.width
                        && c.area.y + c.area.height <= size.height
                );
            }
        }
    }
    a.lan.page = Page::Board;
    go(&mut a, Action::Next);
    assert_eq!(a.lan.offset, capacity(FULL));
    key(&mut a, K::Named(Named::PageDown));
    assert_eq!(a.lan.offset, 14);
    a.lan.rows.truncate(14);
    a.lan.clamp(FULL);
    assert_eq!(a.lan.offset, 7);
    a.lan.page = Page::Add;
    a.lan.offset = 0;
    go(&mut a, Action::Edit(Field::Address));
    key(&mut a, K::Character("192.168.1.10:10080".into()));
    key(&mut a, K::Named(Named::Enter));
    assert_eq!(a.lan.field, Some(Field::Code));
    key(&mut a, K::Character("012x3456".into()));
    assert_eq!(a.lan.code.len(), 6);
    assert!(a
        .lan
        .controls(FULL)
        .iter()
        .any(|c| c.active && c.action == Action::Pair));
    key(&mut a, K::Named(Named::F3));
    assert!(a.lan.code.is_empty());
    assert!(!a.lan.open);
}

#[test]
fn shifted_characters_reach_the_address_and_alias_fields() {
    use keyboard::{
        key::{Code, Physical},
        Location, Modifiers,
    };
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(&dir);
    a.lan.open = true;
    a.lan.page = Page::Add;
    a.lan.field = Some(Field::Address);
    let shifted = |key: &str, modified: &str, physical| {
        keypress(
            iced::Event::Keyboard(keyboard::Event::KeyPressed {
                key: K::Character(key.into()),
                modified_key: K::Character(modified.into()),
                physical_key: Physical::Code(physical),
                location: Location::Standard,
                modifiers: Modifiers::SHIFT,
                text: Some(modified.into()),
            }),
            iced::event::Status::Ignored,
            window::Id::unique(),
        )
        .unwrap()
    };
    key(&mut a, K::Character("10.0.0.1".into()));
    let _ = a.update(shifted(";", ":", Code::Semicolon));
    key(&mut a, K::Character("9978".into()));
    assert_eq!(a.lan.address, "10.0.0.1:9978");
    a.lan.field = Some(Field::Name);
    let _ = a.update(shifted("a", "A", Code::KeyA));
    assert_eq!(a.lan.name, "A");
}

#[test]
fn unverified_connections_are_distinct_and_never_display_old_data() {
    let machine = lan::test_machine(1);
    let mut r = Row::new(machine.host.clone(), false);
    r.record(Instant::now(), 1, percent(80.));
    r.update(Err(lan::ReadError::CheckPairing), machine.addr);
    assert_eq!(r.connection_hint(), None);
    assert!(r.latest(Instant::now()).is_none());
    for issue in [lan::ReadError::CheckPairing, lan::ReadError::Incompatible] {
        r.update(Err(issue), machine.addr);
        assert_eq!(r.status(Instant::now()), Status::Offline);
        assert!(r.latest(Instant::now()).is_none());
        assert_eq!(r.issue, Some(issue));
        assert!(r.connection_hint().is_some());
    }
    r.update(Err(lan::ReadError::Offline), machine.addr);
    assert_eq!(r.connection_hint(), None);
    r.update(Ok(None), machine.addr);
    assert_eq!(r.issue, None);
    assert_eq!(r.status(Instant::now()), Status::Waiting);
}
