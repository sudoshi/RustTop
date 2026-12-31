//! Explicit, local build measurements. No shell interpolation, command logging,
//! process enumeration, environment capture or dashboard configuration access.
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    ffi::OsString,
    io::{self, Read, Write},
    path::Path,
    process::Command,
    sync::mpsc,
    time::{Duration, Instant},
};
use sysinfo::System;

const FORMAT: &str = "rusttop.build";
const LIMIT: u64 = 64 * 1024;

#[derive(Serialize, Deserialize)]
struct Report {
    format: String,
    schema_version: u8,
    rusttop_version: String,
    started_at: String,
    os: String,
    arch: String,
    threads: usize,
    total_memory_bytes: u64,
    interval_ms: u64,
    elapsed_ms: u64,
    exit_code: Option<i32>,
    memory_samples: u64,
    initial_used_bytes: u64,
    peak_used_bytes: u64,
    cpu_covered_ms: u64,
    mean_cpu_percent: Option<f64>,
    peak_cpu_percent: Option<f64>,
}

impl Report {
    fn read(path: &Path) -> io::Result<Self> {
        let meta = path.metadata()?;
        if !meta.is_file() || meta.len() > LIMIT {
            return Err(invalid());
        }
        let mut bytes = vec![];
        std::fs::File::open(path)?
            .take(LIMIT + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > LIMIT {
            return Err(invalid());
        }
        let report: Self = serde_json::from_slice(&bytes)?;
        if report.format != FORMAT
            || report.schema_version != 1
            || report.elapsed_ms == 0
            || report.cpu_covered_ms > report.elapsed_ms
            || report.threads == 0
            || report.memory_samples < 2
            || !(250..=60_000).contains(&report.interval_ms)
            || report.peak_used_bytes < report.initial_used_bytes
            || report.peak_used_bytes > report.total_memory_bytes
            || report.total_memory_bytes == 0
            || report.mean_cpu_percent.is_some() != (report.cpu_covered_ms > 0)
            || report.peak_cpu_percent.is_some() != report.mean_cpu_percent.is_some()
            || report.mean_cpu_percent > report.peak_cpu_percent
            || report
                .mean_cpu_percent
                .into_iter()
                .chain(report.peak_cpu_percent)
                .any(|v| !(0. ..=100.).contains(&v))
            || chrono::DateTime::parse_from_rfc3339(&report.started_at).is_err()
        {
            return Err(invalid());
        }
        Ok(report)
    }

    fn growth(&self) -> u64 {
        self.peak_used_bytes - self.initial_used_bytes
    }

    fn comparison(&self, b: &Self) -> serde_json::Value {
        let mut warnings = vec![];
        if self.exit_code != Some(0) || b.exit_code != Some(0) {
            warnings.push("A build did not exit successfully");
        }
        if self.os != b.os
            || self.arch != b.arch
            || self.threads != b.threads
            || self.total_memory_bytes != b.total_memory_bytes
        {
            warnings.push("Different machine characteristics");
        }
        if self.interval_ms != b.interval_ms {
            warnings.push("Different sampling intervals");
        }
        if [self, b]
            .iter()
            .any(|r| r.cpu_covered_ms as f64 / (r.elapsed_ms as f64) < 0.95)
        {
            warnings.push("CPU coverage below 95% or unavailable");
        }
        if [self, b].iter().any(|r| r.memory_samples < 3) {
            warnings.push("No memory reading during the build");
        }
        json!({
            "format":"rusttop.build-comparison","schema_version":1,
            "scope":"Whole machine during each command", "warnings":warnings,
            "baseline":self, "candidate":b,
            "candidate_minus_baseline":{
                "elapsed_ms": b.elapsed_ms as i128 - self.elapsed_ms as i128,
                "elapsed_percent": 100.*(b.elapsed_ms as f64/self.elapsed_ms as f64-1.),
                "mean_cpu_pp":b.mean_cpu_percent.zip(self.mean_cpu_percent).map(|(a,b)|a-b),
                "peak_cpu_pp":b.peak_cpu_percent.zip(self.peak_cpu_percent).map(|(a,b)|a-b),
                "peak_used_bytes": b.peak_used_bytes as i128 - self.peak_used_bytes as i128,
                "peak_growth_bytes": b.growth() as i128 - self.growth() as i128
            }
        })
    }
}

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Invalid or unsupported RustTop build report",
    )
}

#[derive(Default)]
struct Cpu {
    sum: f64,
    covered: u64,
    peak: Option<f64>,
}

impl Cpu {
    fn add(&mut self, used: f32, elapsed: u64, period: u64) {
        if !(0. ..=100.).contains(&used)
            || elapsed < sysinfo::MINIMUM_CPU_UPDATE_INTERVAL.as_millis() as u64
            || elapsed > period * 2 + 150
        {
            return;
        }
        self.sum += used as f64 * elapsed as f64;
        self.covered += elapsed;
        self.peak = Some(self.peak.map_or(used as f64, |v| v.max(used as f64)));
    }

    fn average(&self) -> Option<f64> {
        let peak = self.peak?;
        Some((self.sum / self.covered as f64).min(peak))
    }
}

fn measure(path: &Path, command: &[OsString], interval_ms: u64) -> io::Result<i32> {
    let Some((program, args)) = command.split_first() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Expected a build command after --",
        ));
    };
    let dest = std::path::absolute(path)?;
    if dest.try_exists()? {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "Build report already exists. Choose a new filename.",
        ));
    }
    // Check writability, then close the probe before starting the child.
    // An interrupted build must not leave a pending report on disk.
    let directory = dest.parent().ok_or_else(invalid)?;
    tempfile::NamedTempFile::new_in(directory)?.close()?;
    let mut sys = System::new();
    sys.refresh_memory();
    sys.refresh_cpu_usage();
    let initial = sys.used_memory();
    let mut peak = initial;
    let mut samples = 1;
    let mut cpu = Cpu::default();
    let started_at = chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, false);
    let start = Instant::now();
    let mut child = Command::new(program).args(args).spawn()?;
    let (tx, rx) = mpsc::sync_channel(1);
    // Measure the time of process exit independently of polling cadence.
    std::thread::spawn(move || {
        let result = child.wait();
        let _ = tx.send((start.elapsed(), result));
    });
    let mut last = 0;
    let (elapsed_ms, status) = loop {
        let result = match rx.recv_timeout(Duration::from_millis(interval_ms)) {
            Ok((at, result)) => Some((at, result?)),
            Err(mpsc::RecvTimeoutError::Timeout) => None,
            Err(e) => return Err(io::Error::other(e)),
        };
        let elapsed = result
            .as_ref()
            .map(|(d, _)| *d)
            .unwrap_or_else(|| start.elapsed());
        let ms = (elapsed.as_millis() as u64).max(1);
        sys.refresh_cpu_usage();
        sys.refresh_memory();
        samples += 1;
        peak = peak.max(sys.used_memory());
        cpu.add(sys.global_cpu_usage(), ms.saturating_sub(last), interval_ms);
        last = ms;
        if let Some((_, status)) = result {
            break (ms, status);
        }
    };
    let report = Report {
        format: FORMAT.into(),
        schema_version: 1,
        rusttop_version: env!("CARGO_PKG_VERSION").into(),
        started_at,
        os: std::env::consts::OS.into(),
        arch: std::env::consts::ARCH.into(),
        threads: sys.cpus().len(),
        total_memory_bytes: sys.total_memory(),
        interval_ms,
        elapsed_ms,
        exit_code: status.code(),
        memory_samples: samples,
        initial_used_bytes: initial,
        peak_used_bytes: peak,
        cpu_covered_ms: cpu.covered.min(elapsed_ms),
        mean_cpu_percent: cpu.average(),
        peak_cpu_percent: cpu.peak,
    };
    let mut output = tempfile::NamedTempFile::new_in(directory)?;
    serde_json::to_writer_pretty(&mut output, &report)?;
    writeln!(output)?;
    output.as_file().sync_all()?;
    output.persist_noclobber(&dest).map_err(|e| e.error)?;
    eprintln!("Saved build report to {}", dest.display());
    Ok(status.code().unwrap_or(1))
}

pub(crate) fn run(cli: &crate::config::Cli) -> io::Result<i32> {
    if let [a, b] = cli.compare_builds.as_slice() {
        let comparison = Report::read(a)?.comparison(&Report::read(b)?);
        let mut output = io::stdout().lock();
        serde_json::to_writer_pretty(&mut output, &comparison)?;
        writeln!(output)?;
        Ok(0)
    } else {
        measure(
            cli.measure_build.as_deref().ok_or_else(invalid)?,
            &cli.command,
            cli.interval.unwrap_or(500).clamp(250, 60_000),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Cli;
    use clap::Parser;
    #[test]
    fn arguments_require_an_explicit_command_and_cannot_start_the_server() {
        let m = Cli::try_parse_from([
            "rust_top",
            "--measure-build",
            "out.json",
            "--",
            "cargo",
            "build",
            "--locked",
        ])
        .unwrap();
        assert_eq!(m.command[2], "--locked");
        for args in [
            vec!["--measure-build", "out.json"],
            vec!["--", "cargo"],
            vec!["--compare-builds", "a", "b", "--api"],
            vec!["--compare-builds", "a", "b", "--replay", "c"],
        ] {
            assert!(Cli::try_parse_from(std::iter::once("rust_top").chain(args)).is_err());
        }
    }
    #[test]
    fn elapsed_cpu_ignores_long_gaps_and_short_builds() {
        let mut cpu = Cpu::default();
        cpu.add(90., 1, 500);
        cpu.add(90., 1500, 500);
        assert_eq!(cpu.average(), None);
        cpu.add(10., 500, 500);
        cpu.add(70., 1000, 500);
        assert_eq!(cpu.average(), Some(50.));
        assert_eq!(cpu.covered, 1500);
    }

    #[test]
    fn reports_are_versioned_checked_and_directional() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("build.json");
        let data = serde_json::json!({"format":"rusttop.build","schema_version":1,"rusttop_version":"0.9.0",
            "started_at":"2026-12-31T12:59:12+00:00","os":"linux","arch":"x86_64","threads":4,
            "total_memory_bytes":9999,"interval_ms":500,"elapsed_ms":1000,"exit_code":0,
            "memory_samples":3,"initial_used_bytes":100,"peak_used_bytes":800,"cpu_covered_ms":1000,
            "mean_cpu_percent":40.0,"peak_cpu_percent":50.0});
        std::fs::write(&path, data.to_string()).unwrap();
        let a = Report::read(&path).unwrap();
        let mut b = Report::read(&path).unwrap();
        b.elapsed_ms = 500;
        b.cpu_covered_ms = 0;
        b.mean_cpu_percent = None;
        b.peak_cpu_percent = None;
        b.exit_code = Some(1);
        let result = a.comparison(&b);
        assert_eq!(result["candidate_minus_baseline"]["elapsed_percent"], -50.);
        assert!(result["candidate_minus_baseline"]["mean_cpu_pp"].is_null());
        assert_eq!(result["warnings"].as_array().unwrap().len(), 2);
        for (key, value) in [
            ("schema_version", 2),
            ("elapsed_ms", 0),
            ("peak_used_bytes", 33),
            ("peak_cpu_percent", 101),
        ] {
            let mut malformed = data.clone();
            malformed[key] = value.into();
            std::fs::write(&path, malformed.to_string()).unwrap();
            assert!(Report::read(&path).is_err());
        }
        assert!(measure(&path, &["nonexistent".into()], 500)
            .is_err_and(|e| e.kind() == io::ErrorKind::AlreadyExists));
    }
}
