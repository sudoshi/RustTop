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

pub(super) fn serve(profile: &Profile, exit: &AtomicBool, gpu_allowed: bool) -> Result<()> {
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
        .spawn(move || worker.sample(initial.gpu && gpu_allowed))
        .map_err(io)?;
    let ready = profile.ready();
    let result = match &ready {
        Ok(_) => serve_loop(profile, exit, listener, &cache),
        Err(error) => Err(error.clone()),
    };
    if let Ok(mut guard) = cache.inner.lock() {
        guard.closed = true;
        cache.changed.notify_one();
    }
    let _ = sampler.join();
    result
}

// Pause accepts while the account settings are unavailable. Existing
// workers separately recheck authorization before returning any readings.
fn refresh_state(profile: &Profile) -> Result<State> {
    let mut state = profile.read()?;
    if state.enabled && !state.background && profile.lease("window")?.is_some() {
        state = profile.change(|s| {
            if !s.background {
                s.stop()
            }
            Ok(s.clone())
        })?;
    }
    if state
        .invitation
        .as_ref()
        .is_some_and(|i| i.remaining() == 0)
    {
        // Expiration is enforced again when pairing. A full disk must not
        // interrupt existing viewers if removing the expired code fails.
        let _ = profile.change(|s| {
            if s.invitation.as_ref().is_some_and(|i| i.remaining() == 0) {
                s.invitation = None;
            }
            Ok(())
        });
    }
    Ok(state)
}

fn with_retry<T>(mut op: impl FnMut() -> Result<T>) -> Result<T> {
    for _ in 0..3 {
        if let Ok(value) = op() {
            return Ok(value);
        }
        thread::sleep(Duration::from_millis(125));
    }
    op()
}

fn accept_pause(kind: std::io::ErrorKind) -> Option<Duration> {
    use std::io::ErrorKind::*;
    match kind {
        WouldBlock => Some(Duration::from_millis(80)),
        Interrupted | ConnectionAborted | ConnectionReset | TimedOut | ConnectionRefused
        | NetworkDown | NetworkUnreachable | HostUnreachable => Some(Duration::from_millis(40)),
        InvalidInput | Unsupported => None,
        // Resource exhaustion and platform-specific transient errors.
        _ => Some(Duration::from_millis(400)),
    }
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
            let state = with_retry(|| refresh_state(profile))?;
            if !state.enabled {
                break;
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
                if let Ok(worker) =
                    thread::Builder::new()
                        .name("lan-reading".into())
                        .spawn(move || {
                            // No packet contents, socket addresses or pairing errors in logs.
                            let _ = protocol::respond(stream, &profile, &cache);
                        })
                {
                    connections.push(worker);
                } else {
                    thread::sleep(Duration::from_millis(100));
                }
            }
            Ok(_) => (),
            Err(e) => {
                let Some(pause) = accept_pause(e.kind()) else {
                    return Err(io(e));
                };
                thread::sleep(pause)
            }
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
pub fn start(
    profile: &Profile,
    gpu_allowed: bool,
    configure: impl FnOnce(&mut State) -> Result<()>,
) -> Result<()> {
    let _control = prepare(profile, configure)?;
    let result = spawn(profile, gpu_allowed, Duration::from_secs(6));
    if result.is_err() {
        profile.change(|s| {
            s.stop();
            Ok(())
        })?;
    }
    result
}

#[cfg(windows)]
pub(super) fn resume(profile: &Profile) -> Result<()> {
    // The Run entry is a short-lived launcher. The actual agent starts
    // detached from the console with CREATE_NO_WINDOW below.
    let _control = profile.lease("control")?.ok_or("Agent settings are busy")?;
    let s = profile.read()?;
    if s.login && s.enabled && s.background && !profile.running() {
        // Competing startup programs can delay the child at sign-in.
        spawn(profile, true, Duration::from_secs(30))?;
    }
    Ok(())
}

fn spawn(profile: &Profile, gpu_allowed: bool, timeout: Duration) -> Result<()> {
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
    if !gpu_allowed {
        command.arg("--skip-gpu");
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::{
            Foundation::{SetHandleInformation, HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE},
            System::Console::{
                GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
            },
        };
        // A shell or installer may have given the launcher inheritable
        // pipes. Redirecting the three child streams alone does not prevent
        // a spare inherited handle from keeping the caller waiting for EOF.
        for slot in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            // SAFETY: only clear the inheritance flag on this process's
            // standard handles. We own none of them and close none of them.
            unsafe {
                let handle = GetStdHandle(slot);
                if !handle.is_null() && handle != INVALID_HANDLE_VALUE {
                    SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0);
                }
            }
        }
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
        if started.elapsed() > timeout {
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::ErrorKind;

    #[test]
    fn transient_accept_failures_and_brief_settings_outages_are_recoverable() {
        for kind in [
            ErrorKind::ConnectionReset,
            ErrorKind::ConnectionAborted,
            ErrorKind::Interrupted,
            ErrorKind::WouldBlock,
            ErrorKind::PermissionDenied,
        ] {
            assert!(accept_pause(kind).is_some());
        }
        assert!(accept_pause(ErrorKind::InvalidInput).is_none());
        let mut attempts = 0;
        let retry = with_retry(|| {
            attempts += 1;
            if attempts == 2 {
                Ok(17)
            } else {
                Err("busy".into())
            }
        });
        assert_eq!(retry, Ok(17));
        let mut attempts = 0;
        let persistent = with_retry::<()>(|| {
            attempts += 1;
            Err("unreadable".into())
        });
        assert!(persistent.is_err());
        assert_eq!(attempts, 4);
    }
}
