//! Freeze evidence when preview opens. Only these whitelisted fields can leave
//! the dashboard. Names are opt-in for every report, including the newcomer.
use super::{evidence::Evidence, *};
use serde_json::{json, Value};
use std::{io, path::Path};

pub(super) struct Preview {
    original: Evidence,
    pub time: String,
    recorded_at: Option<String>,
    pub show_names: bool,
    pub saved: Option<Result<PathBuf, String>>,
}

impl Preview {
    pub fn new(e: &Evidence, sample: &Sample) -> Self {
        Self {
            original: e.clone(),
            time: sample.time.clone(),
            recorded_at: sample.recorded_at.clone(),
            show_names: false,
            saved: None,
        }
    }

    pub fn toggle_names(&mut self) {
        self.show_names = !self.show_names;
        self.saved = None;
    }

    pub fn visible(&self) -> Evidence {
        let mut e = self.original.clone();
        if !self.show_names {
            for row in &mut e.rows {
                row.name = "Hidden".into();
            }
            if let Some((name, _)) = &mut e.newcomer {
                *name = "Hidden".into();
            }
        }
        e
    }

    fn json(&self) -> Value {
        let e = self.visible();
        let cpu = e.kind == 0;
        let processes: Vec<_> = e
            .rows
            .iter()
            .map(|row| {
                json!({
                    "pid": row.key.0, "start_unix_seconds": row.key.1,
                    "name": self.show_names.then_some(&*row.name),
                    "before": row.before, "after": row.after, "delta": row.delta
                })
            })
            .collect();
        let newcomer = e.newcomer.as_ref().map(|(name, value)| {
            json!({
                "name": self.show_names.then_some(&**name), "value": value,
                "observation": if e.newcomer_at_marker { "marker" } else { "event_average" }
            })
        });
        json!({
            "format": "rusttop.event", "schema_version": 1, "rusttop_version": env!("CARGO_PKG_VERSION"),
            "marker_at": self.recorded_at,
            "metric": if cpu { "cpu" } else { "ram" },
            "marker_local_time": self.time, "onset_ms": e.onset_ms, "marker_ms": e.fired_ms,
            "threshold_percent": e.threshold, "baseline_percent": e.baseline, "event_percent": e.value,
            "comparison": if cpu { "elapsed_time_average" } else { "previous_reading" },
            "baseline_ms": if cpu { Some(e.baseline_ms) } else { None },
            "process_unit": if cpu { "percent_of_machine" } else { "bytes" },
            "delta_unit": if cpu { "percentage_points" } else { "bytes" },
            "names_redacted": !self.show_names, "processes": processes,
            "started": e.baseline.map(|_| e.started), "exited": e.baseline.map(|_| e.exited),
            "incomplete": e.baseline.map(|_| e.incomplete), "newcomer": newcomer,
        })
    }

    pub fn save(&mut self, dir: &Path) {
        // Repeated Enter events must not create duplicates.
        if matches!(self.saved, Some(Ok(_))) {
            return;
        }
        self.saved = Some(
            write_new(dir, "event", "json", |file| {
                serde_json::to_writer_pretty(file, &self.json()).map_err(io::Error::other)
            })
            .map_err(|e| e.to_string()),
        );
    }
}

/// Create with private permissions on Unix. Make the final name visible only
/// after writing succeeds, and never replace an existing user file.
pub(super) fn write_new(
    dir: &Path,
    prefix: &str,
    extension: &str,
    write: impl FnOnce(&mut std::fs::File) -> io::Result<()>,
) -> io::Result<PathBuf> {
    let dir = std::path::absolute(dir)?;
    std::fs::create_dir_all(&dir)?;
    let mut temp = tempfile::NamedTempFile::new_in(&dir)?;
    write(temp.as_file_mut())?;
    temp.as_file().sync_all()?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S-%f");
    let path = dir.join(format!("{prefix}-{stamp}.{extension}"));
    temp.persist_noclobber(&path).map_err(|e| e.error)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dashboard::evidence::Change;

    fn fixture() -> Preview {
        Preview::new(
            &Evidence {
                kind: 0,
                threshold: 85.,
                baseline_ms: 15_000,
                onset_ms: 45_000,
                fired_ms: 47_000,
                value: 92.,
                baseline: Some(11.),
                started: 1,
                exited: 2,
                incomplete: 3,
                newcomer: Some(("sensitive-launch".into(), 8.)),
                newcomer_at_marker: false,
                rows: vec![Change {
                    key: (12, 345),
                    name: "sensitive-process".into(),
                    before: 10.,
                    after: 24.,
                    delta: 14.,
                }],
            },
            &Sample {
                time: "12:00:30".into(),
                recorded_at: Some("2026-12-31T12:00:30.045-05:00".into()),
                ..Default::default()
            },
        )
    }

    #[test]
    fn explicit_export_matches_preview_and_redacts_both_name_sources() {
        let mut p = fixture();
        let dir = tempfile::tempdir().unwrap();
        let visible = p.visible();
        assert_eq!(&*visible.rows[0].name, "Hidden");
        assert_eq!(&*visible.newcomer.unwrap().0, "Hidden");
        assert_eq!(dir.path().read_dir().unwrap().count(), 0);
        p.save(dir.path());
        p.save(dir.path());
        assert_eq!(dir.path().read_dir().unwrap().count(), 1);
        let path = p.saved.as_ref().unwrap().as_ref().unwrap();
        let text = std::fs::read_to_string(path).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(path.metadata().unwrap().permissions().mode() & 0o077, 0);
        }
        assert!(!text.contains("sensitive"));
        let j: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(j, p.json());
        assert_eq!(j["schema_version"], 1);
        assert_eq!(j["marker_at"], "2026-12-31T12:00:30.045-05:00");
        assert_eq!(j["rusttop_version"], env!("CARGO_PKG_VERSION"));
        assert!(path.is_absolute());
        assert_eq!(j["marker_ms"], visible.fired_ms);
        assert_eq!(j["processes"][0]["delta"], visible.rows[0].delta);
        assert_eq!(j["processes"][0]["name"], Value::Null);
        assert_eq!(j["newcomer"]["name"], Value::Null);
        assert_eq!(j["incomplete"], 3);
        p.toggle_names();
        assert!(p.saved.is_none());
        assert_eq!(p.json()["processes"][0]["name"], "sensitive-process");
        assert_eq!(p.json()["newcomer"]["name"], "sensitive-launch");
    }

    #[test]
    fn no_baseline_is_not_zero_and_failures_leave_no_partial_files() {
        let mut p = fixture();
        p.original.kind = 1;
        p.original.baseline = None;
        p.original.rows.clear();
        p.original.newcomer = None;
        assert_eq!(p.json()["started"], Value::Null);
        assert_eq!(p.json()["baseline_ms"], Value::Null);
        assert_eq!(p.json()["delta_unit"], "bytes");
        let dir = tempfile::tempdir().unwrap();
        let result = write_new(dir.path(), "broken", "json", |_| {
            Err(io::Error::other("failed"))
        });
        assert!(result.is_err());
        assert_eq!(dir.path().read_dir().unwrap().count(), 0);
        let file = dir.path().join("reports");
        std::fs::write(&file, "original").unwrap();
        p.save(&file);
        assert!(matches!(p.saved, Some(Err(_))));
        assert_eq!(std::fs::read_to_string(file).unwrap(), "original");
    }
}
