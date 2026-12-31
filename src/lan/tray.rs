//! Optional menu for the *separate* agent process. No dashboard or telemetry
//! subscriptions are created. A missing desktop must not break headless use.
use super::{agent, io, Profile, Result};
use iced_winit::winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::WindowId,
};
use std::{
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};
use tray_icon::{
    menu::{Menu, MenuEvent, MenuItem},
    Icon, TrayIcon, TrayIconBuilder,
};

fn icon() -> std::result::Result<TrayIcon, Box<dyn std::error::Error>> {
    let status = MenuItem::new("RustTop   ·   Sharing on", false, None);
    let show = MenuItem::with_id("agent-view", "Open local network", true, None);
    let stop = MenuItem::with_id("agent-stop", "Stop sharing", true, None);
    let menu = Menu::with_items(&[&status, &show, &stop])?;
    let pixels =
        image::load_from_memory(include_bytes!("../../assets/icons/rust_top_32.png"))?.into_rgba8();
    Ok(TrayIconBuilder::new()
        .with_icon(Icon::from_rgba(pixels.into_raw(), 32, 32)?)
        .with_tooltip("RustTop   ·   LAN sharing on")
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(true)
        .with_menu_on_right_click(true)
        .build()?)
}

struct AgentMenu {
    profile: Profile,
    icon: Option<TrayIcon>,
    agent: thread::JoinHandle<Result<()>>,
}

impl AgentMenu {
    fn launch(&self) -> std::io::Result<()> {
        let mut cmd = Command::new(std::env::current_exe()?);
        cmd.arg("--config")
            .arg(&self.profile.config)
            .arg("--lan")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let mut child = cmd.spawn()?;
        thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }
}

impl ApplicationHandler for AgentMenu {
    fn resumed(&mut self, _: &ActiveEventLoop) {
        if self.icon.is_none() {
            self.icon = icon().ok();
        }
    }
    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        if self.agent.is_finished() {
            self.icon = None;
            events.exit();
            return;
        }
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            match event.id().as_ref() {
                "agent-view" => {
                    let _ = self.launch();
                }
                "agent-stop" => {
                    let _ = self.profile.change(|state| {
                        state.stop();
                        Ok(())
                    });
                }
                _ => (),
            }
        }
        events.set_control_flow(ControlFlow::WaitUntil(
            Instant::now() + Duration::from_millis(300),
        ));
    }
}

pub(super) fn serve(profile: Profile, gpu_allowed: bool) -> Result<()> {
    let mut builder = EventLoop::builder();
    #[cfg(target_os = "macos")]
    {
        use iced_winit::winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
        builder
            .with_activation_policy(ActivationPolicy::Accessory)
            .with_activate_ignoring_other_apps(false)
            .with_default_menu(false);
    }
    let Ok(events) = builder.build() else {
        return agent::serve(&profile, &AtomicBool::new(false), gpu_allowed);
    };
    let exit = Arc::new(AtomicBool::new(false));
    let flag = exit.clone();
    let p = profile.clone();
    let agent = thread::Builder::new()
        .name("lan-agent".into())
        .spawn(move || agent::serve(&p, &flag, gpu_allowed))
        .map_err(io)?;
    let mut menu = AgentMenu {
        profile,
        icon: None,
        agent,
    };
    let result = events.run_app(&mut menu);
    exit.store(true, Ordering::Release);
    menu.agent
        .join()
        .map_err(|_| "Agent stopped unexpectedly")??;
    result.map_err(|_| "Agent menu unavailable".into())
}
