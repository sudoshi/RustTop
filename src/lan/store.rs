//! Account-local, crash-safe pairing state. The dashboard, CLI and background
//! agent share this file but never write it without an exclusive update lock.
use super::*;
use rand::{rngs::OsRng, Rng, RngCore};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use zeroize::{ZeroizeOnDrop, Zeroizing};

const MAX_FILE: u64 = 128 * 1024;
pub const ATTEMPTS: u8 = 5;
pub const LIFETIME: u64 = 120;

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub fn new_id() -> String {
    format!("{:032x}", OsRng.r#gen::<u128>())
}
pub fn is_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|c| c.is_ascii_hexdigit())
}

#[derive(Clone, Serialize, Deserialize, ZeroizeOnDrop)]
pub struct Secret(pub [u8; 32]);
impl Secret {
    pub fn random() -> Self {
        let mut bytes = Self([0; 32]);
        OsRng.fill_bytes(&mut bytes.0);
        bytes
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grant {
    pub id: String,
    pub secret: Secret,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Viewer {
    pub name: String,
    pub grant: Grant,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Machine {
    pub host: Host,
    pub addr: Address,
    pub grant: Grant,
}

#[derive(Clone, Serialize, Deserialize, ZeroizeOnDrop)]
pub struct Invitation {
    pub id: String,
    pub pin: String,
    pub created: u64,
    pub attempts: u8,
}
impl Invitation {
    pub fn new() -> Self {
        Self {
            id: new_id(),
            pin: format!("{:06}", OsRng.gen_range(0..1_000_000_u32)),
            created: now(),
            attempts: 0,
        }
    }
    pub fn remaining(&self) -> u64 {
        now()
            .checked_sub(self.created)
            .map_or(0, |age| LIFETIME.saturating_sub(age))
    }
    pub fn open(&self) -> bool {
        self.remaining() > 0 && self.attempts < ATTEMPTS
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct State {
    pub version: u8,
    pub id: String,
    pub name: String,
    pub port: u16,
    pub enabled: bool,
    pub loopback: bool,
    pub discoverable: bool,
    pub interval: u8,
    pub background: bool,
    pub login: bool,
    pub tray: bool,
    pub gpu: bool,
    pub invitation: Option<Invitation>,
    pub viewers: Vec<Viewer>,
    pub machines: Vec<Machine>,
}
impl Default for State {
    fn default() -> Self {
        Self {
            version: VERSION,
            id: new_id(),
            name: default_name(),
            port: PORT,
            enabled: false,
            loopback: false,
            discoverable: true,
            interval: 2,
            background: true,
            login: false,
            tray: false,
            gpu: true,
            invitation: None,
            viewers: Vec::new(),
            machines: Vec::new(),
        }
    }
}
impl State {
    pub fn host(&self) -> Host {
        Host {
            id: self.id.clone(),
            name: self.name.clone(),
            os: platform().into(),
        }
    }
    pub fn check(&self) -> Result<()> {
        use std::collections::HashSet;
        let mut ids = HashSet::new();
        let valid = self.version == VERSION
            && self.host().valid()
            && self.port >= 1024
            && INTERVALS.contains(&self.interval)
            && (!self.login || self.background)
            && self.invitation.as_ref().is_none_or(|i| {
                self.enabled && is_id(&i.id) && is_code(&i.pin) && i.attempts <= ATTEMPTS
            })
            && self.viewers.len() <= LIMIT
            && self.machines.len() <= LIMIT
            && self
                .viewers
                .iter()
                .all(|v| valid_name(&v.name) && is_id(&v.grant.id) && ids.insert(&v.grant.id))
            && self.machines.iter().all(|m| {
                m.host.valid()
                    && m.host.id != self.id
                    && ids.insert(&m.host.id)
                    && is_id(&m.grant.id)
                    && allowed(&m.addr)
            });
        if valid {
            Ok(())
        } else {
            Err("Invalid LAN settings or unsupported version".into())
        }
    }
    pub fn stop(&mut self) {
        self.enabled = false;
        self.invitation = None;
    }
    pub fn remember(&mut self, machine: Machine) -> Result<()> {
        if self.id == machine.host.id {
            return Err("This machine is already shown locally".into());
        }
        if let Some(prev) = self
            .machines
            .iter_mut()
            .find(|m| m.host.id == machine.host.id)
        {
            *prev = machine;
        } else if self.machines.len() < LIMIT {
            self.machines.push(machine);
        } else {
            return Err("Remove a saved machine before adding another".into());
        }
        Ok(())
    }
}

#[derive(Clone)]
pub struct Profile {
    pub config: PathBuf,
    dir: PathBuf,
    #[cfg(windows)]
    pub system: bool,
}
impl Profile {
    pub fn new(config: &Path) -> Self {
        let config = std::path::absolute(config).unwrap_or_else(|_| config.to_owned());
        let mut dir = config.clone().into_os_string();
        dir.push(".lan");
        Self {
            config,
            dir: dir.into(),
            #[cfg(windows)]
            system: false,
        }
    }

    #[cfg(windows)]
    pub fn service() -> Result<Self> {
        let exe = std::env::current_exe().map_err(io)?;
        let dir = exe
            .parent()
            .ok_or("Missing executable directory")?
            .join("AgentState");
        // Only the MSI provisions this directory for LocalService, SYSTEM and
        // Administrators. Never substitute a caller-selected path.
        if !dir.is_dir() {
            return Err("Use the MSI-installed copy for system service control".into());
        }
        Ok(Self {
            config: dir.join("service.toml"),
            dir,
            system: true,
        })
    }

    fn file(&self) -> PathBuf {
        self.dir.join("settings.bin")
    }
    pub fn exists(&self) -> bool {
        self.file().try_exists().unwrap_or(true)
    }
    pub fn default_location(&self) -> bool {
        self.config == Self::new(&crate::config::default_config_path()).config
    }

    fn check_dir(&self, create: bool) -> Result<bool> {
        let meta = match fs::symlink_metadata(&self.dir) {
            Ok(info) => info,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if !create {
                    return Ok(false);
                }
                let mut builder = fs::DirBuilder::new();
                #[cfg(unix)]
                {
                    use std::os::unix::fs::DirBuilderExt;
                    builder.mode(0o700);
                }
                builder.recursive(true).create(&self.dir).map_err(io)?;
                fs::symlink_metadata(&self.dir).map_err(io)?
            }
            Err(e) => return Err(io(e)),
        };
        if !meta.is_dir() {
            return Err("LAN settings need a private directory".into());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            // SAFETY: geteuid takes no arguments.
            if meta.mode() & 0o077 != 0 || meta.uid() != unsafe { libc::geteuid() } {
                return Err("LAN settings directory must be private to your account".into());
            }
        }
        Ok(true)
    }

    pub fn read(&self) -> Result<State> {
        if !self.check_dir(false)? {
            return Ok(State::default());
        }
        // No file handles to the old settings may remain open when the
        // writer replaces them, including across processes on Windows.
        let guard = self.lock("update")?;
        guard.lock_shared().map_err(io)?;
        self.read_locked()
    }

    fn read_locked(&self) -> Result<State> {
        let path = self.file();
        match fs::symlink_metadata(&path) {
            Ok(m) if m.is_file() && m.len() <= MAX_FILE => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(State::default()),
            _ => return Err("Cannot read LAN settings safely".into()),
        }
        let mut raw = Zeroizing::new(Vec::new());
        File::open(path)
            .map_err(io)?
            .take(MAX_FILE + 1)
            .read_to_end(&mut raw)
            .map_err(io)?;
        if raw.len() as u64 > MAX_FILE {
            return Err("LAN settings too large".into());
        }
        #[cfg(windows)]
        let raw = windows_store::transform(&raw, false, self.system)?;
        let state: State =
            serde_json::from_slice(&raw).map_err(|_| "Could not decode private LAN settings")?;
        state.check()?;
        Ok(state)
    }

    fn lock(&self, name: &str) -> Result<File> {
        self.check_dir(true)?;
        let mut opts = OpenOptions::new();
        opts.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600).custom_flags(libc::O_NOFOLLOW);
        }
        opts.open(self.dir.join(name)).map_err(io)
    }
    pub fn lease(&self, name: &str) -> Result<Option<File>> {
        let file = self.lock(name)?;
        match file.try_lock() {
            Ok(()) => Ok(Some(file)),
            Err(std::fs::TryLockError::WouldBlock) => Ok(None),
            Err(std::fs::TryLockError::Error(e)) => Err(io(e)),
        }
    }
    pub fn running(&self) -> bool {
        // Readers are compatible with other readers. Only an agent can
        // hold the exclusive lock. A crashed process releases it via the OS.
        self.dir.join("running").exists()
            && self.lock("running").is_ok_and(|file| {
                matches!(
                    file.try_lock_shared(),
                    Err(std::fs::TryLockError::WouldBlock)
                )
            })
    }
    pub(super) fn ready(&self) -> Result<File> {
        // The exclusive owner lock already prevents a duplicate listener.
        // Wait for any in-flight status readers before announcing readiness.
        let ready = self.lock("running")?;
        ready.lock().map_err(io)?;
        Ok(ready)
    }
    pub fn change<T>(&self, edit: impl FnOnce(&mut State) -> Result<T>) -> Result<T> {
        let file = self.lock("update")?;
        file.lock().map_err(io)?;
        let mut state = self.read_locked()?;
        let result = edit(&mut state)?;
        state.check()?;
        let data =
            Zeroizing::new(serde_json::to_vec(&state).map_err(|_| "Could not encode settings")?);
        #[cfg(windows)]
        let data = windows_store::transform(&data, true, self.system)?;
        let mut tmp = tempfile::NamedTempFile::new_in(&self.dir).map_err(io)?;
        tmp.write_all(&data).map_err(io)?;
        tmp.as_file().sync_all().map_err(io)?;
        tmp.persist(self.file()).map_err(|e| io(e.error))?;
        Ok(result)
    }
    pub fn invite(&self) -> Result<Invitation> {
        self.change(|s| {
            if !s.enabled || !self.running() {
                return Err("Start sharing before requesting a code".into());
            }
            if s.viewers.len() >= LIMIT {
                return Err("Revoke a viewer before pairing another".into());
            }
            let invitation = Invitation::new();
            s.invitation = Some(invitation.clone());
            Ok(invitation)
        })
    }
    pub fn revoke(&self, id: &str) -> Result<()> {
        self.change(|s| {
            let count = s.viewers.len();
            s.viewers.retain(|v| v.grant.id != id);
            if count == s.viewers.len() {
                return Err("Unknown viewer".into());
            }
            Ok(())
        })
    }
    pub fn forget(&self, id: &str) -> Result<()> {
        self.change(|s| {
            let count = s.machines.len();
            s.machines.retain(|m| m.host.id != id);
            if count == s.machines.len() {
                return Err("Unknown machine".into());
            }
            Ok(())
        })
    }
    /// Keep a verified change of address or display name, but never bring
    /// back a removed pairing or change one that has since been replaced.
    pub fn update_machine(&self, previous: &Machine, addr: Address, host: &Host) -> Result<()> {
        self.change(|s| {
            let current = s
                .machines
                .iter_mut()
                .find(|m| {
                    m.host.id == previous.host.id
                        && m.grant.id == previous.grant.id
                        && m.addr == previous.addr
                })
                .ok_or("This pairing changed")?;
            if host.id != current.host.id || host.os != current.host.os {
                return Err("Unexpected machine identity".into());
            }
            current.host.name = host.name.clone();
            current.addr = addr;
            Ok(())
        })
    }
}

#[cfg(windows)]
mod windows_store {
    use super::*;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{
            CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
        },
    };
    use zeroize::Zeroize;
    pub fn transform(input: &[u8], seal: bool, system: bool) -> Result<Zeroizing<Vec<u8>>> {
        let data = CRYPT_INTEGER_BLOB {
            cbData: input.len() as u32,
            pbData: input.as_ptr().cast_mut(),
        };
        let mut out = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: null_mut(),
        };
        // SAFETY: the bounded input lives through the call. DPAPI allocates the output
        // with LocalAlloc and we clear and release it before returning.
        unsafe {
            let ok = if seal {
                let scope = if system {
                    windows_sys::Win32::Security::Cryptography::CRYPTPROTECT_LOCAL_MACHINE
                } else {
                    0
                };
                CryptProtectData(
                    &data,
                    null(),
                    null(),
                    null_mut(),
                    null(),
                    CRYPTPROTECT_UI_FORBIDDEN | scope,
                    &mut out,
                )
            } else {
                CryptUnprotectData(
                    &data,
                    null_mut(),
                    null(),
                    null_mut(),
                    null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut out,
                )
            };
            if ok == 0 || out.pbData.is_null() {
                return Err("Cannot open LAN settings for this account".into());
            }
            let bytes = std::slice::from_raw_parts_mut(out.pbData, out.cbData as usize);
            let result = Zeroizing::new(bytes.to_vec());
            bytes.zeroize();
            LocalFree(out.pbData.cast());
            Ok(result)
        }
    }
}
