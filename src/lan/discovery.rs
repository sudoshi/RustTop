//! Browse only RustTop DNS-SD announcements. An offer is a hint for the
//! address, never authority to read metrics or change a saved identity.
use super::*;
use mdns_sd::{IfKind, IfPredicate, Receiver, ServiceDaemon, ServiceEvent, ServiceInfo};
use std::net::IpAddr;

const SERVICE: &str = "_rusttop._tcp.local.";
const UNAVAILABLE: &str = "Discovery unavailable. Enter the machine's private IP instead.";

fn interface(ip: IpAddr) -> bool {
    matches!(ip,IpAddr::V4(ip) if private(ip) && !ip.is_loopback())
}

pub fn local_addresses() -> Vec<Ipv4Addr> {
    let mut all = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|i| match i.ip() {
            IpAddr::V4(ip) if private(ip) && !ip.is_loopback() => Some(ip),
            _ => None,
        })
        .collect::<Vec<_>>();
    all.sort_unstable();
    all.dedup();
    all
}

struct Daemon(ServiceDaemon);
impl Daemon {
    fn new() -> Result<Self> {
        let d = Self(ServiceDaemon::new().map_err(|_| UNAVAILABLE)?);
        d.0.disable_interface(IfKind::Predicate(IfPredicate::new(|n| !interface(n.ip()))))
            .map_err(|_| UNAVAILABLE)?;
        Ok(d)
    }
}
impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.shutdown();
    }
}

pub(super) struct Advert {
    daemon: Daemon,
    full: String,
}
impl Advert {
    pub fn open(s: &State) -> Result<Self> {
        let d = Daemon::new()?;
        let instance = format!("rusttop-{}", s.id);
        let props = [
            ("v", "1"),
            ("id", &s.id),
            ("name", &s.name),
            ("os", platform()),
        ];
        let service = ServiceInfo::new(
            SERVICE,
            &instance,
            &format!("{instance}.local."),
            "",
            s.port,
            &props[..],
        )
        .map_err(|_| UNAVAILABLE)?
        .enable_addr_auto();
        let full = service.get_fullname().to_owned();
        d.0.register(service).map_err(|_| UNAVAILABLE)?;
        Ok(Self { daemon: d, full })
    }
}
impl Drop for Advert {
    fn drop(&mut self) {
        let _ = self.daemon.0.unregister(&self.full);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub host: Host,
    pub addr: Address,
}
pub struct Browser {
    _daemon: Daemon,
    events: Receiver<ServiceEvent>,
    known: Vec<(String, Offer)>,
}
impl Browser {
    pub fn open() -> Result<Self> {
        let d = Daemon::new()?;
        let events = d.0.browse(SERVICE).map_err(|_| UNAVAILABLE)?;
        Ok(Self {
            _daemon: d,
            events,
            known: Vec::new(),
        })
    }
    pub fn offers(&mut self, local: &str) -> Vec<Offer> {
        for event in self.events.try_iter().take(128) {
            match event {
                ServiceEvent::ServiceResolved(s) if s.get_property_val_str("v") == Some("1") => {
                    let prop = |k: &str| s.get_property_val_str(k).unwrap_or_default().to_owned();
                    let host = Host {
                        id: prop("id"),
                        name: prop("name"),
                        os: prop("os"),
                    };
                    if !host.valid() || host.id == local {
                        continue;
                    }
                    let Some(ip) = s
                        .get_addresses_v4()
                        .into_iter()
                        .filter(|ip| private(*ip) && !ip.is_loopback())
                        .min()
                    else {
                        continue;
                    };
                    let addr = Address::new(ip, s.get_port());
                    if !allowed(&addr) {
                        continue;
                    }
                    self.known.retain(|(_, o)| o.host.id != host.id);
                    if self.known.len() < 64 {
                        self.known
                            .push((s.get_fullname().to_string(), Offer { host, addr }));
                    }
                }
                ServiceEvent::ServiceRemoved(_, fullname) => {
                    self.known.retain(|(full, _)| *full != fullname)
                }
                _ => (),
            }
        }
        let mut out: Vec<_> = self.known.iter().map(|(_, o)| o.clone()).collect();
        out.sort_by(|a, b| {
            a.host
                .name
                .cmp(&b.host.name)
                .then(a.host.id.cmp(&b.host.id))
        });
        out
    }
}
