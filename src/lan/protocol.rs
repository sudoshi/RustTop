//! The only operations on this port are enrollment and one aggregate sample.
//! SPAKE2 binds the six-digit code to a one-use Noise channel. Each approved
//! viewer receives an independent random PSK inside that channel. Reconnects
//! use that PSK with a fresh Noise handshake. No code or bearer token on wire.
use super::{
    agent::Cache,
    store::{new_id, Grant, Secret, Viewer},
    *,
};
use snow::{Builder, TransportState};
use spake2::{Ed25519Group, Identity, Password, Spake2};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

const PAIR: &[u8] = b"rusttop-lan/1/pair";
const READ: &[u8] = b"rusttop-lan/1/reading/";
const PATTERN: &str = "Noise_NNpsk0_25519_ChaChaPoly_BLAKE2s";
const MAX: usize = 2048;
const DEADLINE: Duration = Duration::from_secs(5);
const INVALID: &str = "Unexpected LAN response";
const AUTH: &str = "Could not verify this connection";
const PIN: &str = "Check the pairing code or request a new one";

struct Wire {
    stream: TcpStream,
    end: Instant,
}
impl Wire {
    fn new(stream: TcpStream) -> Self {
        let _ = stream.set_nodelay(true);
        Self {
            stream,
            end: Instant::now() + DEADLINE,
        }
    }
    fn connect(addr: Address) -> Result<Self> {
        if !allowed(&addr) {
            return Err("Use a private LAN address".into());
        }
        TcpStream::connect_timeout(&addr.into(), Duration::from_secs(2))
            .map(Self::new)
            .map_err(|_| "Machine unavailable".into())
    }
    fn left(&self) -> WireResult<Duration> {
        self.end
            .checked_duration_since(Instant::now())
            .filter(|d| !d.is_zero())
            .ok_or(ReadError::Offline)
    }
    fn fill(&mut self, mut bytes: &mut [u8]) -> WireResult<()> {
        while !bytes.is_empty() {
            self.stream
                .set_read_timeout(Some(self.left()?))
                .map_err(|_| ReadError::Offline)?;
            let n = match self.stream.read(bytes) {
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => {
                    return Err(ReadError::CheckPairing);
                }
                Err(_) => return Err(ReadError::Offline),
                Ok(n) => n,
            };
            if n == 0 {
                return Err(ReadError::CheckPairing);
            }
            bytes = &mut bytes[n..];
        }
        Ok(())
    }
    fn recv(&mut self) -> WireResult<Vec<u8>> {
        let mut len = [0; 2];
        self.fill(&mut len)?;
        let count = u16::from_be_bytes(len) as usize;
        if !(1..=MAX).contains(&count) {
            return Err(ReadError::Incompatible);
        }
        let mut msg = vec![0; count];
        self.fill(&mut msg)?;
        Ok(msg)
    }
    fn send(&mut self, data: &[u8]) -> WireResult<()> {
        if data.is_empty() || data.len() > MAX {
            return Err(ReadError::Incompatible);
        }
        self.stream
            .set_write_timeout(Some(self.left()?))
            .map_err(|_| ReadError::Offline)?;
        self.stream
            .write_all(&(data.len() as u16).to_be_bytes())
            .map_err(|_| ReadError::Offline)?;
        self.stream.write_all(data).map_err(|_| ReadError::Offline)
    }

    fn exchange(&mut self, code: &str, client: bool) -> Result<Zeroizing<Vec<u8>>> {
        let password = Password::new(code.as_bytes());
        let a = Identity::new(b"RustTop viewer v1");
        let b = Identity::new(b"RustTop agent v1");
        let (session, original) = if client {
            Spake2::<Ed25519Group>::start_a(&password, &a, &b)
        } else {
            Spake2::<Ed25519Group>::start_b(&password, &a, &b)
        };
        self.send(&original)?;
        let msg = self.recv()?;
        session
            .finish(&msg)
            .map(Zeroizing::new)
            .map_err(|_| PIN.into())
    }

    fn authenticate(mut self, client: bool, context: &[u8], key: &[u8]) -> WireResult<Channel> {
        use ReadError::CheckPairing;
        let builder = Builder::new(PATTERN.parse().map_err(|_| CheckPairing)?)
            .prologue(context)
            .map_err(|_| CheckPairing)?
            .psk(0, key.try_into().map_err(|_| CheckPairing)?)
            .map_err(|_| CheckPairing)?;
        let mut state = if client {
            builder.build_initiator()
        } else {
            builder.build_responder()
        }
        .map_err(|_| CheckPairing)?;
        let mut buf = [0; MAX];
        for sending in [client, !client] {
            if sending {
                let n = state
                    .write_message(&[], &mut buf)
                    .map_err(|_| CheckPairing)?;
                self.send(&buf[..n])?;
            } else if state
                .read_message(&self.recv()?, &mut buf)
                .map_err(|_| CheckPairing)?
                != 0
            {
                return Err(ReadError::Incompatible);
            }
        }
        Ok(Channel {
            wire: self,
            noise: state.into_transport_mode().map_err(|_| CheckPairing)?,
        })
    }
}

struct Channel {
    wire: Wire,
    noise: TransportState,
}
impl Channel {
    fn send(&mut self, data: &[u8]) -> Result<()> {
        let mut buf = [0; MAX];
        let n = self
            .noise
            .write_message(data, &mut buf)
            .map_err(|_| INVALID)?;
        self.wire.send(&buf[..n]).map_err(String::from)
    }
    fn recv(&mut self) -> Result<Zeroizing<Vec<u8>>> {
        let mut buf = Zeroizing::new(vec![0; MAX]);
        let n = self
            .noise
            .read_message(&self.wire.recv()?, &mut buf)
            .map_err(|_| AUTH)?;
        buf.truncate(n);
        Ok(buf)
    }
    fn expect(&mut self, message: &[u8]) -> Result<()> {
        if self.recv()?.as_slice() != message {
            return Err(INVALID.into());
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    host: Host,
    grant: Grant,
}
// Additive fields are accepted within a version. Identity, ranges and
// the protocol version are still checked after authenticated decoding.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Snapshot {
    pub version: u8,
    pub host: Host,
    pub interval: u8,
    pub serial: u64,
    pub age_ms: u64,
    pub reading: Reading,
}
impl Snapshot {
    fn valid(&self, machine: &Machine) -> bool {
        self.version == VERSION
            && self.host.valid()
            && self.host.id == machine.host.id
            && self.host.os == machine.host.os
            && INTERVALS.contains(&self.interval)
            && self.age_ms <= (2 * self.interval as u64 + 1) * 1000
            && self.reading.valid()
    }
}

/// Save a new pairing only after the remote agent has confirmed it. The
/// optional expected ID is from the discovery entry the user selected.
pub fn pair(profile: &Profile, addr: Address, code: &str, expected: Option<&str>) -> Result<Host> {
    if !is_code(code) {
        return Err("Enter exactly six digits".into());
    }
    // Establish a stable local ID on first use before contacting the host.
    let local = profile.change(|s| Ok(s.host()))?;
    let mut wire = Wire::connect(addr)?;
    wire.send(PAIR)?;
    let key = wire.exchange(code, true).map_err(|_| PIN)?;
    let mut channel = wire.authenticate(true, PAIR, &key).map_err(|_| PIN)?;
    channel.send(local.name.as_bytes())?;
    let receipt: Receipt = serde_json::from_slice(&channel.recv()?).map_err(|_| INVALID)?;
    if !receipt.host.valid()
        || !store::is_id(&receipt.grant.id)
        || expected.is_some_and(|id| id != receipt.host.id)
    {
        return Err("The responding machine did not match".into());
    }
    if receipt.host.id == local.id {
        return Err("Already shown as this machine".into());
    }
    let state = profile.read()?;
    if state.machines.len() >= LIMIT && !state.machines.iter().any(|m| m.host.id == receipt.host.id)
    {
        return Err("Remove a saved machine before adding another".into());
    }
    channel.send(b"accept")?;
    channel.expect(b"paired")?;
    profile.change(|s| {
        s.remember(Machine {
            host: receipt.host.clone(),
            addr,
            grant: receipt.grant,
        })
    })?;
    Ok(receipt.host)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadError {
    Offline,
    CheckPairing,
    Incompatible,
}
impl From<ReadError> for String {
    fn from(value: ReadError) -> Self {
        match value {
            ReadError::Offline => "Machine unavailable. Check sharing and the network.",
            ReadError::CheckPairing => {
                "Could not verify the connection. Check the address and pair again if needed."
            }
            ReadError::Incompatible => {
                "Incompatible reading. Check the RustTop version on both machines."
            }
        }
        .to_owned()
    }
}

type WireResult<T> = std::result::Result<T, ReadError>;
pub type Fetch = WireResult<Option<Snapshot>>;

/// None is an authenticated agent still warming up its sensors.
pub fn fetch(machine: &Machine, addr: Address) -> Fetch {
    let mut wire = Wire::connect(addr).map_err(|_| ReadError::Offline)?;
    let header = [READ, machine.grant.id.as_bytes()].concat();
    wire.send(&header)?;
    let mut channel = wire.authenticate(true, &header, &machine.grant.secret.0)?;
    channel.send(b"snapshot").map_err(|_| ReadError::Offline)?;
    let data = channel.recv().map_err(|_| ReadError::Offline)?;
    if data.as_slice() == b"waiting" {
        return Ok(None);
    }
    let snapshot: Snapshot = serde_json::from_slice(&data).map_err(|_| ReadError::Incompatible)?;
    if !snapshot.valid(machine) {
        return Err(ReadError::Incompatible);
    }
    Ok(Some(snapshot))
}

fn accept_pair(profile: &Profile, mut wire: Wire) -> Result<()> {
    // Reserve a try under the same lock as cancellation and completion.
    let ticket = profile.change(|s| {
        let inv = s.invitation.as_mut().filter(|t| t.open()).ok_or(PIN)?;
        inv.attempts += 1;
        Ok(inv.clone())
    })?;
    let key = wire.exchange(&ticket.pin, false)?;
    let mut channel = wire.authenticate(false, PAIR, &key)?;
    let name = String::from_utf8(channel.recv()?.to_vec()).map_err(|_| INVALID)?;
    if !valid_name(&name) {
        return Err(INVALID.into());
    }
    let receipt = Receipt {
        host: profile.read()?.host(),
        grant: Grant {
            id: new_id(),
            secret: Secret::random(),
        },
    };
    let json = Zeroizing::new(serde_json::to_vec(&receipt).map_err(|_| INVALID)?);
    channel.send(&json)?;
    channel.expect(b"accept")?;
    profile.change(|s| {
        if !s.enabled
            || s.viewers.len() >= LIMIT
            || !s
                .invitation
                .as_ref()
                .is_some_and(|i| i.id == ticket.id && i.remaining() > 0)
        {
            return Err(PIN.into());
        }
        s.invitation = None;
        s.viewers.push(Viewer {
            name,
            grant: receipt.grant,
        });
        Ok(())
    })?;
    channel.send(b"paired")
}

pub(super) fn respond(stream: TcpStream, profile: &Profile, cache: &Cache) -> Result<()> {
    let mut wire = Wire::new(stream);
    let header = wire.recv()?;
    let state = profile.read()?;
    if !state.enabled {
        return Err(AUTH.into());
    }
    if header == PAIR {
        if !state.invitation.is_some_and(|t| t.open()) {
            return Err(PIN.into());
        }
        return accept_pair(profile, wire);
    }
    let id = header
        .strip_prefix(READ)
        .and_then(|v| std::str::from_utf8(v).ok())
        .ok_or(INVALID)?;
    let viewer = state
        .viewers
        .iter()
        .find(|v| v.grant.id == id)
        .ok_or(AUTH)?;
    let mut channel = wire.authenticate(false, &header, &viewer.grant.secret.0)?;
    channel.expect(b"snapshot")?;
    // Do not let an in-flight handshake outlive a revocation.
    let s = profile.read()?;
    if !s.enabled || !s.viewers.iter().any(|v| v.grant.id == id) {
        return Err(AUTH.into());
    }
    match cache.snapshot(&s) {
        Some(frame) => channel.send(&serde_json::to_vec(&frame).map_err(|_| INVALID)?),
        None => channel.send(b"waiting"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    #[test]
    fn delayed_responses_are_network_failures() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let mut wire = Wire::new(TcpStream::connect(listener.local_addr().unwrap()).unwrap());
        let (_peer, _) = listener.accept().unwrap();
        wire.end = Instant::now() + Duration::from_millis(40);
        assert_eq!(wire.recv(), Err(ReadError::Offline));
        // Also cover a request whose total deadline has already elapsed.
        wire.end = Instant::now();
        assert_eq!(wire.recv(), Err(ReadError::Offline));
    }

    #[test]
    fn additive_readings_keep_identity_ranges_and_version_checks() {
        let machine = test_machine(1);
        let mut frame = serde_json::json!({
            "version":VERSION, "host":machine.host,"interval":2,"serial":100,"age_ms":3,
            "reading":{"cpu":32.0,"storage":{"free":1024,"total":4096,"future":"ignored"},
                       "future_metric":42}, "future_field":true
        });
        frame["host"]["future"] = serde_json::json!("test");
        let mut parsed: Snapshot = serde_json::from_value(frame).unwrap();
        assert!(parsed.valid(&machine));
        assert_eq!(parsed.reading.cpu, Some(32.));
        assert_eq!(parsed.reading.storage.unwrap().used(), 75.);
        assert!(!serde_json::to_string(&parsed).unwrap().contains("future"));
        parsed.version += 1;
        assert!(!parsed.valid(&machine));
        parsed.version = VERSION;
        parsed.reading.cpu = Some(101.);
        assert!(!parsed.valid(&machine));
        parsed.reading.cpu = None;
        parsed.host.id = new_id();
        assert!(!parsed.valid(&machine));
    }
    #[test]
    fn paired_channel_roundtrip() {
        let s = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let addr = s.local_addr().unwrap();
        let pin = store::Invitation::new();
        std::thread::scope(|scope| {
            let t = scope.spawn(|| {
                let mut wire = Wire::new(s.accept().unwrap().0);
                let key = wire.exchange(&pin.pin, false).unwrap();
                let mut ch = wire.authenticate(false, PAIR, &key).unwrap();
                ch.expect(b"test").unwrap();
                ch.send(b"ok").unwrap();
            });
            let mut wire = Wire::new(TcpStream::connect(addr).unwrap());
            let key = wire.exchange(&pin.pin, true).unwrap();
            let mut ch = wire.authenticate(true, PAIR, &key).unwrap();
            ch.send(b"test").unwrap();
            ch.expect(b"ok").unwrap();
            t.join().unwrap();
        });
    }
}
