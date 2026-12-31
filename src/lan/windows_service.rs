//! Optional boot-time mode for a machine without a signed-in user.
//! The MSI registers a demand-start LocalService and provisions its state
//! directory. Desktop sign-in and service settings stay separate.
use super::{agent, io, Profile, Result};
use ::windows_service::{
    define_windows_service,
    service::{
        ServiceControl, ServiceControlAccept, ServiceExitCode, ServiceState, ServiceStatus,
        ServiceType,
    },
    service_control_handler::{self, ServiceControlHandlerResult},
    service_dispatcher,
};
use std::{
    ffi::OsString,
    process::Command,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

const SERVICE: &str = "RustTopLan";
define_windows_service!(entry, run);

pub fn dispatch() -> Result<()> {
    service_dispatcher::start(SERVICE, entry).map_err(|e| e.to_string())
}
fn run(_: Vec<OsString>) {
    let exit = Arc::new(AtomicBool::new(false));
    let flag = exit.clone();
    let Ok(handler) = service_control_handler::register(SERVICE, move |cmd| match cmd {
        ServiceControl::Stop | ServiceControl::Shutdown => {
            flag.store(true, Ordering::Release);
            ServiceControlHandlerResult::NoError
        }
        ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
        _ => ServiceControlHandlerResult::NotImplemented,
    }) else {
        return;
    };
    let mut status = ServiceStatus {
        service_type: ServiceType::OWN_PROCESS,
        current_state: ServiceState::Running,
        controls_accepted: ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN,
        exit_code: ServiceExitCode::Win32(0),
        checkpoint: 0,
        wait_hint: Duration::default(),
        process_id: None,
    };
    if handler.set_service_status(status.clone()).is_err() {
        return;
    }
    if Profile::service()
        .and_then(|p| agent::serve(&p, &exit, true))
        .is_err()
    {
        status.exit_code = ServiceExitCode::ServiceSpecific(1);
    }
    status.current_state = ServiceState::Stopped;
    status.controls_accepted = ServiceControlAccept::empty();
    let _ = handler.set_service_status(status);
}

fn control(args: &[&str]) -> Result<()> {
    let sc = std::path::PathBuf::from(
        std::env::var_os("SystemRoot").ok_or("Missing Windows system directory")?,
    )
    .join("System32")
    .join("sc.exe");
    let result = Command::new(sc).args(args).output().map_err(io)?;
    if result.status.success() {
        Ok(())
    } else {
        Err("Check the installed RustTop service and administrator permissions".into())
    }
}
pub fn autostart(on: bool) -> Result<()> {
    control(&[
        "config",
        SERVICE,
        "start=",
        if on { "auto" } else { "demand" },
    ])
}
pub fn start(profile: &Profile) -> Result<()> {
    control(&["start", SERVICE])?;
    let at = Instant::now();
    while at.elapsed() < Duration::from_secs(8) {
        if profile.running() {
            return autostart(true);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err("Could not start the installed service. Check the port.".into())
}
