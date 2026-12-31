use super::*;
use crate::config::Cli;
use clap::Parser;
use std::{
    fs,
    net::TcpListener,
    sync::{atomic::AtomicBool, Arc},
    time::{Duration, Instant},
};

#[test]
fn addresses_require_a_local_ipv4_and_unprivileged_port() {
    for ip in [
        "192.168.1.4",
        "10.1.1.1",
        "172.16.0.1",
        "172.31.255.254",
        "169.254.1.1",
        "127.0.0.1",
    ] {
        assert_eq!(address(ip).unwrap().port(), PORT);
        assert_eq!(address(&format!("{ip}:65535")).unwrap().port(), 65535);
    }
    for invalid in [
        "",
        "localhost",
        "example.org:8080",
        "0.0.0.0",
        "192.0.2.1",
        "172.32.1.2",
        "10.0.0.1:22",
        "10.0.0.1:65536",
        "[::1]:9999",
    ] {
        assert!(address(invalid).is_err());
    }
    assert!(valid_name("MacBook Pro - 2"));
    assert!(
        !valid_name("  name  ")
            && !valid_name("name\n")
            && !valid_name("")
            && !valid_name(&"A".repeat(33))
    );
    assert!(is_code("012345"));
    assert!(!is_code("12345") && !is_code("12 345") && !is_code("1234567"));
}
#[test]
fn commands_keep_secrets_out_of_argv_and_modes_separate() {
    for conflict in ["--mini", "--summary", "--api", "--record-history"] {
        assert!(Cli::try_parse_from(["rt", "--lan", conflict]).is_err());
    }
    assert!(Cli::try_parse_from(["rt", "--lan", "--replay", "foo"]).is_err());
    assert!(
        Cli::try_parse_from(["rt", "machines", "pair", "192.168.0.1", "--code", "000000"]).is_err()
    );
    assert!(Cli::try_parse_from(["rt", "agent", "start", "--network", "--loopback"]).is_err());
    let profile =
        Cli::try_parse_from(["rt", "agent", "status", "--config", "personal.toml"]).unwrap();
    assert_eq!(
        profile.config.unwrap(),
        std::path::PathBuf::from("personal.toml")
    );
    assert!(profile.lan_command.is_some());
}

#[test]
fn private_profile_is_lazy_and_rejected_edits_are_atomic() {
    let dir = tempfile::tempdir().unwrap();
    let p = Profile::new(&dir.path().join("local.toml"));
    let defaults = p.read().unwrap();
    assert_eq!((defaults.interval, defaults.port), (2, PORT));
    assert!(
        !defaults.enabled && !defaults.login && !defaults.tray && defaults.invitation.is_none()
    );
    assert!(!p.running() && !p.exists());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    assert!(p.invite().is_err());
    p.change(|s| {
        s.name = "Saved value".into();
        Ok(())
    })
    .unwrap();
    assert!(p
        .change(|s| {
            s.name = "New value".into();
            s.interval = 0;
            Ok(())
        })
        .is_err());
    let s = p.read().unwrap();
    assert_eq!(s.name, "Saved value");
    let some = p.lease("test").unwrap().unwrap();
    assert!(p.lease("test").unwrap().is_none());
    drop(some);
    assert!(p.lease("test").unwrap().is_some());
    fs::write(dir.path().join("local.toml.lan/settings.bin"), b"corrupt").unwrap();
    assert!(p.read().is_err());
    assert!(p.change(|_| Ok(())).is_err());
}

#[test]
fn parallel_profile_updates_have_no_lost_changes_and_respect_limits() {
    let dir = tempfile::tempdir().unwrap();
    let p = Profile::new(&dir.path().join("test.toml"));
    p.change(|_| Ok(())).unwrap();
    std::thread::scope(|scope| {
        for i in 0..LIMIT {
            let profile = &p;
            scope.spawn(move || profile.change(|s| s.remember(test_machine(i))).unwrap());
        }
    });
    assert_eq!(p.read().unwrap().machines.len(), LIMIT);
    assert!(p.change(|s| s.remember(test_machine(99))).is_err());
    p.change(|s| s.remember(test_machine(1))).unwrap();
    let mut invalid = test_machine(100);
    invalid.addr = "192.0.2.1:9000".parse().unwrap();
    let mut s = State::default();
    s.machines.push(invalid);
    assert!(s.check().is_err());
}

#[test]
fn invitation_lifetime_and_attempt_budget_survive_reloading() {
    let dir = tempfile::tempdir().unwrap();
    let p = Profile::new(&dir.path().join("machine"));
    let _guard = p.lease("running").unwrap().unwrap();
    p.change(|s| {
        s.enabled = true;
        Ok(())
    })
    .unwrap();
    let first = p.invite().unwrap();
    assert!(first.open() && first.remaining() <= store::LIFETIME);
    let second = p.invite().unwrap();
    assert_ne!(first.id, second.id);
    p.change(|s| {
        s.invitation.as_mut().unwrap().attempts = store::ATTEMPTS;
        Ok(())
    })
    .unwrap();
    assert!(!p.read().unwrap().invitation.unwrap().open());
    p.change(|s| {
        let i = s.invitation.as_mut().unwrap();
        i.attempts = 0;
        i.created = store::now() - store::LIFETIME;
        Ok(())
    })
    .unwrap();
    assert!(!p.read().unwrap().invitation.unwrap().open());
    p.change(|s| {
        s.invitation.as_mut().unwrap().created = store::now() + 60;
        Ok(())
    })
    .unwrap();
    assert!(!p.read().unwrap().invitation.unwrap().open());
    p.change(|s| {
        s.stop();
        Ok(())
    })
    .unwrap();
    assert!(p.read().unwrap().invitation.is_none());
}

#[cfg(unix)]
#[test]
fn unix_state_rejects_non_private_or_redirected_locations() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let dir = tempfile::tempdir().unwrap();
    let p = Profile::new(&dir.path().join("monitor.toml"));
    let path = dir.path().join("monitor.toml.lan");
    symlink(dir.path(), &path).unwrap();
    assert!(p.read().is_err());
    fs::remove_file(&path).unwrap();
    p.change(|_| Ok(())).unwrap();
    assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o077, 0);
    assert_eq!(
        fs::metadata(path.join("settings.bin"))
            .unwrap()
            .permissions()
            .mode()
            & 0o077,
        0
    );
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(p.read().is_err());
}

#[test]
fn window_only_sharing_stops_when_the_dashboard_lease_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let p = Profile::new(&dir.path().join("host.toml"));
    let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    p.change(|s| {
        s.enabled = true;
        s.loopback = true;
        s.port = port;
        s.background = false;
        s.gpu = false;
        Ok(())
    })
    .unwrap();
    let window = p.lease("window").unwrap().unwrap();
    let flag = Arc::new(AtomicBool::new(false));
    let exit = flag.clone();
    let profile = p.clone();
    let worker = std::thread::spawn(move || agent::serve(&profile, &exit, true));
    let start = Instant::now();
    while !p.running() && start.elapsed() < Duration::from_secs(4) {
        std::thread::sleep(Duration::from_millis(25));
    }
    let running = p.running();
    drop(window);
    let start = Instant::now();
    while p.running() && start.elapsed() < Duration::from_secs(4) {
        std::thread::sleep(Duration::from_millis(25));
    }
    flag.store(true, std::sync::atomic::Ordering::Release);
    worker.join().unwrap().unwrap();
    assert!(running && !p.running() && !p.read().unwrap().enabled);
}

#[test]
fn simultaneous_readers_observe_complete_updates_and_never_signal_false_readiness() {
    let dir = tempfile::tempdir().unwrap();
    let p = Profile::new(&dir.path().join("shared.toml"));
    p.change(|s| {
        s.name = "Host 1".into();
        s.interval = 1;
        Ok(())
    })
    .unwrap();
    drop(p.ready().unwrap());
    let start = std::sync::Barrier::new(5);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                start.wait();
                for _ in 0..35 {
                    let state = p.read().unwrap();
                    assert_eq!(state.name, format!("Host {}", state.interval));
                    assert!(!p.running());
                }
            });
        }
        start.wait();
        for i in 0..20 {
            p.change(|s| {
                s.interval = INTERVALS[i % 4];
                s.name = format!("Host {}", s.interval);
                Ok(())
            })
            .unwrap();
        }
    });
    let _ready = p.ready().unwrap();
    assert!(p.running());
}

#[test]
fn a_verified_move_does_not_restore_a_forgotten_machine_or_overwrite_a_new_pair() {
    let dir = tempfile::tempdir().unwrap();
    let profile = Profile::new(&dir.path().join("viewer.toml"));
    let machine = test_machine(1);
    let mut host = machine.host.clone();
    host.name = "New alias".into();
    let changed = address("10.39.0.7:10000").unwrap();
    profile.change(|s| s.remember(machine.clone())).unwrap();
    profile.update_machine(&machine, changed, &host).unwrap();
    let current = profile.read().unwrap().machines.into_iter().next().unwrap();
    assert_eq!(current.addr, changed);
    assert_eq!(current.host.name, "New alias");
    assert!(profile.update_machine(&machine, changed, &host).is_err());
    assert!(profile
        .update_machine(&current, machine.addr, &test_machine(2).host)
        .is_err());
    profile.forget(&host.id).unwrap();
    assert!(profile
        .update_machine(&current, machine.addr, &host)
        .is_err());
    profile.change(|s| s.remember(test_machine(1))).unwrap();
    assert!(profile.update_machine(&machine, changed, &host).is_err());
}
