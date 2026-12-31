//! Opt-in Linux cgroup discovery. Only a session-local integer can reach a
//! sample. No socket, container runtime, cgroup path or runtime ID is exported.
use std::collections::HashMap;

const LIMIT: usize = 4096;
const MAX_BYTES: usize = 16 * 1024;

fn runtime_id(data: &str) -> Option<&str> {
    if data.len() > MAX_BYTES {
        return None;
    }
    let valid = |id: &str| id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit());
    let mut found = None;
    for line in data.lines() {
        let Some(path) = line.splitn(3, ':').nth(2).filter(|p| p.starts_with('/')) else {
            continue;
        };
        let mut previous = "";
        let mut kubernetes = false;
        let mut inner = None;
        for part in path.split('/') {
            kubernetes |= matches!(part, "kubepods" | "kubepods.slice");
            if (kubernetes || previous == "docker") && valid(part) {
                inner = Some(part);
            } else if let Some(scope) = part.strip_suffix(".scope") {
                for prefix in ["docker-", "libpod-", "cri-containerd-", "crio-"] {
                    if let Some(id) = scope.strip_prefix(prefix).filter(|v| valid(v)) {
                        inner = Some(id);
                    }
                }
            }
            previous = part;
        }
        if let Some(id) = inner {
            // Conflicting controllers are ambiguous.
            if found.is_some_and(|other: &str| !id.eq_ignore_ascii_case(other)) {
                return None;
            }
            found = Some(id);
        }
    }
    found
}

#[derive(Default)]
struct Aliases(HashMap<String, u16>);

impl Aliases {
    fn number(&mut self, text: &str) -> Option<u16> {
        let id = runtime_id(text)?.to_ascii_lowercase();
        if let Some(n) = self.0.get(&id) {
            return Some(*n);
        }
        if self.0.len() >= LIMIT {
            return None;
        }
        let n = self.0.len() as u16 + 1;
        self.0.insert(id, n);
        Some(n)
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use crate::dashboard::{live::Process, Key};
    use std::{
        io::Read,
        sync::{Arc, Mutex},
        time::{Duration, Instant},
    };

    // The dashboard retains this registry across collector restarts after replay.
    #[derive(Clone, Default)]
    pub(in crate::dashboard) struct Registry(Arc<Mutex<Aliases>>);

    pub(in crate::dashboard) struct Tracker {
        registry: Registry,
        cached: HashMap<Key, Option<u16>>,
        last: Option<Instant>,
    }

    impl Tracker {
        pub fn new(registry: Registry) -> Self {
            Self {
                registry,
                cached: HashMap::new(),
                last: None,
            }
        }

        fn read(&self, root: &std::path::Path, pid: u32) -> Option<u16> {
            let mut text = String::new();
            std::fs::File::open(root.join(format!("{pid}/cgroup")))
                .ok()?
                .take(MAX_BYTES as u64 + 1)
                .read_to_string(&mut text)
                .ok()?;
            self.registry.0.lock().ok()?.number(&text)
        }

        pub fn update(&mut self, tasks: &mut [Process], now: Instant) {
            self.update_from(std::path::Path::new("/proc"), tasks, now)
        }

        fn update_from(&mut self, root: &std::path::Path, tasks: &mut [Process], now: Instant) {
            if self
                .last
                .is_none_or(|at| now.duration_since(at) >= Duration::from_secs(5))
            {
                self.cached.clear();
                self.last = Some(now);
            }
            let mut next = HashMap::with_capacity(tasks.len());
            for task in tasks {
                if task.key.0 == 0 || task.key.1 == 0 {
                    task.container = None;
                    continue;
                }
                task.container = self
                    .cached
                    .get(&task.key)
                    .copied()
                    .unwrap_or_else(|| self.read(root, task.key.0));
                next.insert(task.key, task.container);
            }
            self.cached = next;
        }
    }

    #[test]
    fn membership_expires_and_replay_cannot_reassign_an_alias() {
        let dir = tempfile::tempdir().unwrap();
        let proc = dir.path();
        std::fs::create_dir(proc.join("63")).unwrap();
        let path = proc.join("63/cgroup");
        let registry = Registry::default();
        let mut tracker = Tracker::new(registry.clone());
        let mut rows = [Process {
            key: (63, 100),
            parent: None,
            name: "Test".into(),
            cpu: 2.,
            memory: 0,
            status: sysinfo::ProcessStatus::Run,
            io: None,
            net: None,
            container: None,
        }];
        let start = Instant::now();
        let a = "cd".repeat(32);
        let b = "a1".repeat(32);
        std::fs::write(&path, format!("0::/docker/{a}")).unwrap();
        tracker.update_from(proc, &mut rows, start);
        assert_eq!(rows[0].container, Some(1));
        let saved = serde_json::to_string(&rows).unwrap();
        assert!(!saved.contains(&a) && !saved.contains("docker"));
        std::fs::write(&path, format!("0::/docker/{b}")).unwrap();
        tracker.update_from(proc, &mut rows, start + Duration::from_secs(1));
        assert_eq!(rows[0].container, Some(1));
        rows[0].key.1 += 1;
        tracker.update_from(proc, &mut rows, start + Duration::from_secs(2));
        assert_eq!(rows[0].container, Some(2));
        let mut resumed = Tracker::new(registry);
        resumed.update_from(proc, &mut rows, start + Duration::from_secs(3));
        assert_eq!(rows[0].container, Some(2));
        std::fs::remove_file(&path).unwrap();
        resumed.update_from(proc, &mut rows, start + Duration::from_secs(8));
        assert_eq!(rows[0].container, None);
    }
}
#[cfg(target_os = "linux")]
pub(super) use linux::{Registry, Tracker};

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recognizes_runtime_paths_but_never_collapses_unknowns() {
        let a = "ad".repeat(32);
        let b = "ef".repeat(32);
        let mut aliases = Aliases::default();
        for path in [
            format!("/docker/{a}"),
            format!("/system.slice/docker-{a}.scope"),
            format!("/kubepods/besteffort/pod123/{a}/child"),
            format!("/user.slice/libpod-{}.scope", a.to_uppercase()),
            format!("/kubepods.slice/cri-containerd-{a}.scope"),
            format!("/crio-{a}.scope"),
            format!("/docker/{b}/docker/{a}"),
        ] {
            assert_eq!(aliases.number(&format!("3:cpu:{path}\n0::{path}")), Some(1));
        }
        assert_eq!(aliases.number(&format!("0::/docker/{b}")), Some(2));
        for path in [
            "0::/".to_owned(),
            "0::/docker/abcdef".to_owned(),
            format!("0::/unrelated/{a}"),
            format!("0::/notdocker-{a}.scope"),
            format!("0::/docker/{a}\n2:cpu:/docker/{b}"),
            format!("0::/docker/{a}/{}", "a".repeat(MAX_BYTES)),
        ] {
            assert_eq!(aliases.number(&path), None);
        }
        assert_eq!(aliases.0.len(), 2);
    }
}
