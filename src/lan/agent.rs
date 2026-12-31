//! The agent is a separate headless invocation of the installed RustTop
//! executable. Exactly one listener owns each profile. An idle agent does
//! no hardware collection until a paired viewer asks for a sample.
use super::{discovery::Advert, measure::Collector, *};
use std::{
    net::{SocketAddr, TcpListener},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Condvar, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Default)]
struct Feed {
    demand: Option<Instant>,
    sample: Option<(Instant, Reading)>,
    serial: u64,
    interval: u8,
    closed: bool,
}
#[derive(Default)]
pub(super) struct Cache {
    inner: Mutex<Feed>,
    changed: Condvar,
}
impl Cache {
    pub fn snapshot(&self, state: &State) -> Option<Snapshot> {
        let mut f = self.inner.lock().ok()?;
        f.demand = Some(Instant::now());
        f.interval = state.interval;
        self.changed.notify_one();
        let (at, reading) = f.sample?;
        let age = at.elapsed();
        if age > Duration::from_secs(2 * state.interval as u64 + 1) {
            return None;
        }
        Some(Snapshot {
            version: VERSION,
            host: state.host(),
            interval: state.interval,
            serial: f.serial,
            age_ms: age.as_millis() as u64,
            reading,
        })
    }
    fn sample(&self, gpu: bool) {
        let mut collector = None;
        loop {
            let mut f = self.inner.lock().unwrap();
            if f.closed {
                return;
            }
            if f.demand
                .is_none_or(|d| d.elapsed() > Duration::from_secs(30))
            {
                collector = None;
                f.sample = None;
                drop(self.changed.wait(f).unwrap());
                continue;
            }
            if let Some((last, _)) = f.sample {
                if let Some(left) =
                    Duration::from_secs(f.interval as u64).checked_sub(last.elapsed())
                {
                    drop(self.changed.wait_timeout(f, left).unwrap());
                    continue;
                }
            }
            drop(f);
            let source = collector.get_or_insert_with(|| {
                let c = Collector::new(gpu);
                thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL.max(Duration::from_millis(250)));
                c
            });
            let at = Instant::now();
            let reading = source.read();
            let mut f = self.inner.lock().unwrap();
            f.serial = f.serial.wrapping_add(1);
            f.sample = Some((at, reading));
        }
    }
}

pub(super) fn serve(profile: &Profile, exit: &AtomicBool) -> Result<()> {
    let initial = profile.read()?;
    if !initial.enabled {
        return Ok(());
    }
    let ip = if initial.loopback {
        Ipv4Addr::LOCALHOST
    } else {
        Ipv4Addr::UNSPECIFIED
    };
    let listener = TcpListener::bind(Address::new(ip, initial.port)).map_err(io)?;
    listener.set_nonblocking(true).map_err(io)?;
    let _lock = profile
        .lease("owner")?
        .ok_or("An agent already owns these settings")?;
    profile.change(|s| {
        s.invitation = None;
        Ok(())
    })?;
    let cache = Arc::new(Cache::default());
    // A restarted collector must not look like a duplicate of the last poll.
    cache.inner.lock().unwrap().serial = rand::random();
    let worker = cache.clone();
    let sampler = thread::Builder::new()
        .name("lan-sampler".into())
        .spawn(move || worker.sample(initial.gpu))
        .map_err(io)?;
    let _ready = profile.lease("running")?.ok_or("Agent not ready")?;
    let result = serve_loop(profile, exit, listener, &cache);
    if let Ok(mut guard) = cache.inner.lock() {
        guard.closed = true;
        cache.changed.notify_one();
    }
    let _ = sampler.join();
    result
}

fn serve_loop(
    profile: &Profile,
    exit: &AtomicBool,
    listener: TcpListener,
    cache: &Arc<Cache>,
) -> Result<()> {
    let mut advertised = None;
    let mut refresh = None;

    let mut connections: Vec<thread::JoinHandle<()>> = Vec::new();
    while !exit.load(Ordering::Acquire) {
        if refresh.is_none_or(|at: Instant| at.elapsed() >= Duration::from_millis(500)) {
            let state = profile.read()?;
            if !state.enabled {
                break;
            }
            if !state.background && profile.lease("window")?.is_some() {
                profile.change(|s| {
                    if !s.background {
                        s.stop()
                    }
                    Ok(())
                })?;
                break;
            }
            if state
                .invitation
                .as_ref()
                .is_some_and(|i| i.remaining() == 0)
            {
                profile.change(|s| {
                    if s.invitation.as_ref().is_some_and(|i| i.remaining() == 0) {
                        s.invitation = None;
                    }
                    Ok(())
                })?;
            }
            let desired = (state.discoverable && !state.loopback).then(|| state.name.clone());
            if advertised
                .as_ref()
                .map(|(n, _): &(String, Option<Advert>)| n)
                != desired.as_ref()
            {
                advertised.take();
                advertised = desired.map(|name| {
                    let ad = Advert::open(&state).map_err(|e| eprintln!("{e}")).ok();
                    (name, ad)
                });
            }
            refresh = Some(Instant::now());
        }
        connections.retain(|h| !h.is_finished());
        match listener.accept() {
            Ok((stream, SocketAddr::V4(sender))) => {
                // Accepted sockets may inherit nonblocking mode on BSD.
                if stream.set_nonblocking(false).is_err() {
                    continue;
                }
                if !private(*sender.ip())
                    || !matches!(stream.local_addr(),Ok(SocketAddr::V4(a)) if private(*a.ip()))
                    || connections.len() >= LIMIT
                {
                    continue;
                }
                let profile = profile.clone();
                let cache = cache.clone();
                connections.push(
                    thread::Builder::new()
                        .name("lan-reading".into())
                        .spawn(move || {
                            // No packet contents, socket addresses or pairing errors in logs.
                            let _ = protocol::respond(stream, &profile, &cache);
                        })
                        .map_err(io)?,
                );
            }
            Ok(_) => (),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(80))
            }
            Err(e) => return Err(io(e)),
        }
    }
    Ok(())
}

pub(super) fn prepare(
    profile: &Profile,
    configure: impl FnOnce(&mut State) -> Result<()>,
) -> Result<std::fs::File> {
    let control = profile.lease("control")?.ok_or("Agent settings are busy")?;
    if profile.running() {
        return Err("Sharing is already running".into());
    }
    profile.change(|s| {
        configure(s)?;
        s.enabled = true;
        s.invitation = None;
        Ok(())
    })?;
    Ok(control)
}

/// Start the same binary without inheriting terminal streams. Readiness is
/// signaled by the listener's OS lock, not just a successful process spawn.
pub fn start(profile: &Profile, configure: impl FnOnce(&mut State) -> Result<()>) -> Result<()> {
    let _control = prepare(profile, configure)?;
    let result = spawn(profile);
    if result.is_err() {
        profile.change(|s| {
            s.stop();
            Ok(())
        })?;
    }
    result
}

fn spawn(profile: &Profile) -> Result<()> {
    #[cfg(windows)]
    if profile.system {
        return super::windows_service::start(profile);
    }
    let mut command = Command::new(std::env::current_exe().map_err(io)?);
    command
        .arg("--config")
        .arg(&profile.config)
        .args(["agent", "serve"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command.spawn().map_err(io)?;
    let started = Instant::now();
    loop {
        if child.try_wait().map_err(io)?.is_some() {
            return Err("Agent did not start. Check the port and profile.".into());
        }
        if profile.running() {
            thread::spawn(move || {
                let _ = child.wait();
            });
            return Ok(());
        }
        if started.elapsed() > Duration::from_secs(6) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Agent startup timed out".into());
        }
        thread::sleep(Duration::from_millis(50));
    }
}

pub fn stop(profile: &Profile) -> Result<()> {
    let _control = profile.lease("control")?.ok_or("Agent settings are busy")?;
    profile.change(|s| {
        s.stop();
        Ok(())
    })?;
    let at = Instant::now();
    while profile.running() {
        if at.elapsed() > Duration::from_secs(6) {
            return Err("Sharing disabled. Agent is still stopping.".into());
        }
        thread::sleep(Duration::from_millis(60));
    }
    Ok(())
}
