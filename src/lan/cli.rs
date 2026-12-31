use super::*;
use clap::{Args, Subcommand};
use std::{
    io::{self, IsTerminal, Read},
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

#[derive(Clone, Debug, Subcommand)]
pub enum Command {
    /// Manage this machine's optional, read-only background agent.
    Agent {
        /// Manage the separate machine-wide MSI service from an elevated terminal.
        #[cfg(windows)]
        #[arg(long)]
        system: bool,
        #[command(subcommand)]
        action: Agent,
    },
    /// Pair, list or read explicitly authorized LAN machines.
    Machines {
        #[command(subcommand)]
        action: Machines,
    },
}

#[derive(Clone, Debug, Args)]
pub struct Options {
    /// Name displayed to other machines (1 to 32 characters).
    #[arg(long)]
    name: Option<String>,
    /// Sampling period in seconds (1, 2, 5 or 10).
    #[arg(long)]
    interval: Option<u8>,
    /// TCP port (defaults to 9978).
    #[arg(long)]
    port: Option<u16>,
    /// Restrict sharing to this computer, without discovery.
    #[arg(long, conflicts_with = "network")]
    loopback: bool,
    /// Switch a loopback-only profile back to private LAN sharing.
    #[arg(long)]
    network: bool,
    /// Disable or enable advertising with local DNS-SD.
    #[arg(long, value_name="on|off",value_parser=["on","off"])]
    discovery: Option<String>,
    /// Disable or enable GPU polling on the agent.
    #[arg(long,value_name="on|off",value_parser=["on","off"])]
    gpu: Option<String>,
    /// Show an agent icon when running in a desktop session.
    #[arg(long,value_name="on|off",value_parser=["on","off"])]
    tray: Option<String>,
}
impl Options {
    fn apply(&self, s: &mut State) -> Result<()> {
        if let Some(name) = &self.name {
            if !valid_name(name) {
                return Err("Choose a short name using letters, numbers, spaces or ._-'()".into());
            }
            s.name = name.clone();
        }
        if let Some(interval) = self.interval {
            if !INTERVALS.contains(&interval) {
                return Err("Choose 1, 2, 5 or 10 seconds".into());
            }
            s.interval = interval;
        }
        if let Some(port) = self.port {
            if port < 1024 {
                return Err("Use a port from 1024 to 65535".into());
            }
            s.port = port;
        }
        if self.loopback || self.network {
            s.loopback = self.loopback
        }
        if let Some(v) = &self.discovery {
            s.discoverable = v == "on"
        }
        if let Some(v) = &self.gpu {
            s.gpu = v == "on"
        }
        if let Some(v) = &self.tray {
            s.tray = v == "on"
        }
        s.background = true;
        Ok(())
    }
}
#[derive(Clone, Debug, Subcommand)]
pub enum Agent {
    /// Start sharing in the background. New viewers still need a code.
    Start(Options),
    /// Run in the foreground, for a service manager or terminal.
    Run(Options),
    #[command(hide = true)]
    Serve {
        #[arg(long)]
        skip_gpu: bool,
    },
    #[command(hide = true)]
    Login,
    #[cfg(windows)]
    #[command(hide = true)]
    Service,
    /// Issue a one-time code on this console, valid for two minutes.
    Code,
    /// Invalidate the outstanding code.
    Cancel,
    /// Disable sharing. Existing viewers are remembered.
    Stop,
    /// Show local status and IDs of paired viewers.
    Status,
    /// Revoke one viewer by the ID shown in status.
    Revoke { id: String },
    /// Start the background agent at sign-in for this user.
    Autostart {
        #[arg(value_parser=["on","off"])]
        setting: String,
    },
}
#[derive(Clone, Debug, Subcommand)]
pub enum Machines {
    /// List RustTop agents advertising on this LAN for three seconds.
    Discover,
    /// Pair by private IPv4 address. Enter the code at the prompt or on stdin.
    Pair { address: String },
    /// Show saved machines and their IDs.
    List,
    /// Print a single aggregate reading from one paired machine as JSON.
    Read { id: String },
    /// Remove a saved machine from this viewer.
    Forget { id: String },
}

pub fn execute(cmd: &Command, profile: Profile) -> Result<()> {
    match cmd {
        #[cfg(windows)]
        Command::Agent {
            action,
            system: true,
        } => {
            if !matches!(
                action,
                Agent::Start(_)
                    | Agent::Status
                    | Agent::Stop
                    | Agent::Code
                    | Agent::Revoke { .. }
                    | Agent::Cancel
            ) {
                return Err("Unsupported operation on the system service".into());
            }
            agent_command(action, Profile::service()?)
        }
        Command::Agent { action, .. } => agent_command(action, profile),
        Command::Machines { action } => machines(action, &profile),
    }
}
fn agent_command(cmd: &Agent, p: Profile) -> Result<()> {
    match cmd {
        Agent::Start(opts) | Agent::Run(opts) => {
            #[cfg(windows)]
            if p.system && opts.tray.as_deref() == Some("on") {
                return Err("The system service has no desktop tray".into());
            }
            if matches!(cmd, Agent::Start(_)) {
                start(&p, true, |s| opts.apply(s))?;
                #[cfg(windows)]
                firewall_hint(&p.read()?);
                #[cfg(windows)]
                if p.system {
                    println!("Sharing is on and will start at boot. Use rust_top agent --system code to authorize a viewer.");
                    return Ok(());
                }
                println!("Sharing is on. Use rust_top agent code to authorize a viewer.");
            } else {
                let control = agent::prepare(&p, |s| opts.apply(s))?;
                drop(control);
                let result = agent::serve(&p, &AtomicBool::new(false), true);
                if !p.running() {
                    p.change(|s| {
                        s.stop();
                        Ok(())
                    })?
                }
                result?;
            }
        }
        #[cfg(windows)]
        Agent::Login => agent::resume(&p)?,
        #[cfg(not(windows))]
        Agent::Login => {
            let s = p.read()?;
            if s.enabled && s.login && s.background && !p.running() {
                startup::serve(p, true)?;
            }
        }
        Agent::Serve { skip_gpu } => {
            if p.read()?.enabled {
                startup::serve(p, !skip_gpu)?;
            }
        }
        #[cfg(windows)]
        Agent::Service => return super::windows_service::dispatch(),
        Agent::Code => println!("{}", p.invite()?.pin),
        Agent::Cancel => p.change(|s| {
            s.invitation = None;
            Ok(())
        })?,
        Agent::Stop => {
            stop(&p)?;
            #[cfg(windows)]
            if p.system {
                super::windows_service::autostart(false)?
            }
            println!("Sharing is off.");
        }
        Agent::Status => {
            let state = p.read()?;
            let running = p.running() && state.enabled;
            println!(
                "{} · {} · {} s · TCP {} · {}",
                state.name,
                if running { "Running" } else { "Stopped" },
                state.interval,
                state.port,
                if state.loopback {
                    "Local only"
                } else if state.discoverable {
                    "LAN discovery on"
                } else {
                    "Manual pairing"
                }
            );
            let mode = if state.login {
                "Start at sign-in on"
            } else {
                "Start at sign-in off"
            };
            #[cfg(windows)]
            let mode = if p.system { "Windows service" } else { mode };
            println!("{mode} · {} viewer(s)", state.viewers.len());
            if running && !state.loopback {
                #[cfg(windows)]
                firewall_hint(&state);
                for ip in discovery::local_addresses() {
                    println!("{ip}:{}", state.port)
                }
            }
            for v in state.viewers {
                println!("{}  {}", v.grant.id, v.name)
            }
        }
        Agent::Revoke { id } => p.revoke(id)?,
        Agent::Autostart { setting } => login(&p, setting == "on")?,
    }
    Ok(())
}

#[cfg(windows)]
fn firewall_hint(state: &State) {
    if !state.loopback {
        eprintln!("RustTop does not change Windows Firewall. Allow rust_top.exe inbound TCP {} only from trusted viewers on the Private profile.",state.port);
        if state.discoverable {
            eprintln!("Discovery also uses UDP 5353 on the local subnet. Use a manual address if discovery is blocked.");
        }
    }
}

fn machines(cmd: &Machines, p: &Profile) -> Result<()> {
    let state = p.read()?;
    match cmd {
        Machines::Discover => {
            let mut browser = Browser::open()?;
            std::thread::sleep(Duration::from_secs(3));
            for o in browser.offers(&state.id) {
                println!("{}  {}  {}", o.addr, o.host.os, o.host.name)
            }
        }
        Machines::Pair { address: input } => {
            let addr = address(input)?;
            let code = if io::stdin().is_terminal() {
                Zeroizing::new(rpassword::prompt_password("Six-digit code: ").map_err(super::io)?)
            } else {
                let mut buf = Zeroizing::new(String::new());
                io::stdin()
                    .lock()
                    .take(9)
                    .read_to_string(&mut buf)
                    .map_err(super::io)?;
                buf
            };
            let host = pair(p, addr, code.trim(), None)?;
            println!("{}  {}  {}", host.id, host.os, host.name);
        }
        Machines::List => {
            for m in state.machines {
                println!(
                    "{}  {}  {}  {}   viewer {}",
                    m.host.id,
                    m.addr,
                    m.host.os,
                    m.host.name,
                    &m.grant.id[..8]
                )
            }
        }
        Machines::Read { id } => {
            let machine = state
                .machines
                .iter()
                .find(|m| &m.host.id == id)
                .ok_or("Unknown machine")?;
            let at = Instant::now();
            let frame = loop {
                match fetch(machine, machine.addr)? {
                    None if at.elapsed() < Duration::from_secs(6) => {
                        std::thread::sleep(Duration::from_millis(350))
                    }
                    None => return Err("Waiting for first reading".into()),
                    Some(f) => break f,
                }
            };
            println!(
                "{}",
                serde_json::to_string(&frame).map_err(|_| "Invalid reading")?
            )
        }
        Machines::Forget { id } => p.forget(id)?,
    }
    Ok(())
}
