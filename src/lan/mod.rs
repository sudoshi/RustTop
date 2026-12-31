//! Read-only, opt-in LAN monitoring. No shared endpoint with the HTTP API.
mod agent;
mod cli;
mod discovery;
mod measure;
mod protocol;
mod startup;
mod store;
mod tray;
#[cfg(windows)]
mod windows_service;

pub use agent::{start, stop};
pub use cli::{execute, Command};
pub use discovery::{local_addresses, Browser, Offer};
pub use measure::{accelerator, Pressure, Reading, Storage};
pub use protocol::{fetch, pair, Snapshot};
pub use startup::login;
pub use store::{Machine, Profile, State};

use serde::{Deserialize, Serialize};
use std::net::{Ipv4Addr, SocketAddrV4};

pub const LIMIT: usize = 16;
pub const PORT: u16 = 9978;
pub const INTERVALS: [u8; 4] = [1, 2, 5, 10];
pub const VERSION: u8 = 1;
pub type Address = SocketAddrV4;
pub type Result<T> = std::result::Result<T, String>;
fn io(e: std::io::Error) -> String {
    e.to_string()
}

pub fn private(ip: Ipv4Addr) -> bool {
    ip.is_private() || ip.is_link_local() || ip.is_loopback()
}
pub fn allowed(addr: &Address) -> bool {
    addr.port() >= 1024 && private(*addr.ip())
}
pub fn address(input: &str) -> Result<Address> {
    input
        .trim()
        .parse::<Address>()
        .or_else(|_| {
            input
                .trim()
                .parse::<Ipv4Addr>()
                .map(|ip| Address::new(ip, PORT))
        })
        .ok()
        .filter(allowed)
        .ok_or_else(|| "Enter a private IPv4 address and optional port (1024–65535)".into())
}
pub fn is_code(code: &str) -> bool {
    code.len() == 6 && code.bytes().all(|c| c.is_ascii_digit())
}
pub fn valid_name(name: &str) -> bool {
    (1..=32).contains(&name.len())
        && name.trim() == name
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" ._-'()".contains(&b))
}
pub fn platform() -> &'static str {
    if cfg!(target_os = "macos") {
        "macOS"
    } else if cfg!(windows) {
        "Windows"
    } else {
        "Linux"
    }
}
pub fn default_name() -> String {
    let name = sysinfo::System::host_name().unwrap_or_default();
    let clean: String = name
        .trim_end_matches(".local")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ' ' | '.'))
        .take(32)
        .collect();
    if valid_name(clean.trim()) {
        clean.trim().to_owned()
    } else {
        format!("{} machine", platform())
    }
}
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Host {
    pub id: String,
    pub name: String,
    pub os: String,
}
impl Host {
    pub fn valid(&self) -> bool {
        store::is_id(&self.id)
            && valid_name(&self.name)
            && matches!(self.os.as_str(), "macOS" | "Windows" | "Linux")
    }
}

#[cfg(test)]
pub(crate) fn test_machine(n: usize) -> Machine {
    Machine {
        host: Host {
            id: format!("{n:032x}"),
            name: format!("Host {n}"),
            os: "Linux".into(),
        },
        addr: Address::new(Ipv4Addr::LOCALHOST, PORT),
        grant: store::Grant {
            id: store::new_id(),
            secret: store::Secret::random(),
        },
    }
}

#[cfg(test)]
mod tests;
