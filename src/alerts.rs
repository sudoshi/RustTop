use std::collections::{HashMap, HashSet};
use std::time::Instant;

use serde::Serialize;

use crate::config::AlertConfig;
use crate::metrics::SystemMetrics;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Alert {
    pub key: String,
    pub label: String,
    pub value: f32,
    pub threshold: f32,
    pub unit: AlertUnit,
    pub severity: AlertSeverity,
    pub active_seconds: u64,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub enum AlertSeverity {
    Warning,
    Critical,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub enum AlertUnit {
    Percent,
    Celsius,
}

#[derive(Debug, Clone)]
struct AlertCandidate {
    key: String,
    label: String,
    value: f32,
    threshold: f32,
    unit: AlertUnit,
    severity: AlertSeverity,
}

pub(crate) fn load_thresholds(config: &AlertConfig) -> [f32; 2] {
    [config.cpu_percent, config.memory_percent]
}

#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct LoadState {
    pub onset: Option<u64>,
    pub bookmark: bool,
    pub active: bool,
}

/// CPU and memory share the same elapsed-time rules across both samplers.
/// A bookmark is a single edge. A sustained alert lasts until recovery.
#[derive(Debug, Default)]
pub(crate) struct LoadTracker {
    last: Option<u64>,
    onset: [Option<u64>; 2],
}

impl LoadTracker {
    pub fn observe(
        &mut self,
        ms: u64,
        max_gap: u64,
        cpu: f32,
        ram: f32,
        config: &AlertConfig,
    ) -> [LoadState; 2] {
        let previous = self.last.unwrap_or(ms);
        if self.last.is_some_and(|last| ms <= last) {
            return [LoadState::default(); 2];
        }
        if ms - previous > max_gap {
            self.onset = [None; 2];
        }
        self.last = Some(ms);
        let thresholds = load_thresholds(config);
        [0, 1].map(|i| {
            let value = [cpu, ram][i];
            if !value.is_finite() || !thresholds[i].is_finite() || value < thresholds[i] {
                self.onset[i] = None;
                return LoadState::default();
            }
            let start = *self.onset[i].get_or_insert(ms);
            let elapsed = ms - start;
            LoadState {
                onset: Some(start),
                bookmark: elapsed >= 2_000 && previous.saturating_sub(start) < 2_000,
                active: config.enabled && elapsed / 1_000 >= config.min_duration_seconds,
            }
        })
    }
}

#[derive(Debug, Default)]
pub struct AlertEngine {
    origin: Option<Instant>,
    loads: LoadTracker,
    first_seen: HashMap<String, Instant>,
}

impl AlertEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn evaluate(
        &mut self,
        metrics: &SystemMetrics,
        config: &AlertConfig,
        now: Instant,
        interval_ms: u64,
    ) -> Vec<Alert> {
        if !config.enabled {
            *self = Self::default();
            return Vec::new();
        }

        let ms = now
            .duration_since(*self.origin.get_or_insert(now))
            .as_millis() as u64;
        let values = [metrics.cpu.global_usage, metrics.memory.mem_usage_percent];
        let thresholds = load_thresholds(config);
        let loads = self
            .loads
            .observe(ms, interval_ms * 2 + 150, values[0], values[1], config);
        let mut alerts = Vec::new();
        for (i, state) in loads.iter().enumerate() {
            if let Some(start) = state.onset.filter(|_| state.active) {
                alerts.push(Alert {
                    key: ["cpu", "memory"][i].into(),
                    label: ["CPU", "Memory"][i].into(),
                    value: values[i],
                    threshold: thresholds[i],
                    unit: AlertUnit::Percent,
                    severity: severity_for_percent(values[i], thresholds[i]),
                    active_seconds: (ms - start) / 1000,
                });
            }
        }
        alerts.extend(self.promote_candidates(
            alert_candidates(metrics, config),
            config.min_duration_seconds,
            now,
        ));
        alerts
    }

    fn promote_candidates(
        &mut self,
        candidates: Vec<AlertCandidate>,
        min_duration_seconds: u64,
        now: Instant,
    ) -> Vec<Alert> {
        let active_keys: HashSet<String> = candidates
            .iter()
            .map(|candidate| candidate.key.clone())
            .collect();
        self.first_seen
            .retain(|key, _first_seen| active_keys.contains(key));

        let mut alerts = Vec::new();
        for candidate in candidates {
            let first_seen = *self.first_seen.entry(candidate.key.clone()).or_insert(now);
            let active_seconds = now.duration_since(first_seen).as_secs();
            if active_seconds < min_duration_seconds {
                continue;
            }

            alerts.push(Alert {
                key: candidate.key,
                label: candidate.label,
                value: candidate.value,
                threshold: candidate.threshold,
                unit: candidate.unit,
                severity: candidate.severity,
                active_seconds,
            });
        }
        alerts
    }
}

fn alert_candidates(metrics: &SystemMetrics, config: &AlertConfig) -> Vec<AlertCandidate> {
    let mut alerts = Vec::new();
    push_percent_candidate(
        &mut alerts,
        "swap",
        "Swap",
        metrics.memory.swap_usage_percent,
        config.swap_percent,
    );

    for disk in &metrics.disk.disks {
        push_percent_candidate(
            &mut alerts,
            &format!("disk:{}", disk.mount_point),
            &format!("Disk {}", disk.mount_point),
            disk.usage_percent,
            config.disk_used_percent,
        );
    }

    for gpu in &metrics.gpu.devices {
        device_alerts(&mut alerts, gpu, config);
    }

    for sensor in &metrics.sensors.components {
        if let Some(temp) = sensor.temperature {
            let critical_threshold = sensor
                .critical
                .unwrap_or(config.sensor_critical_c)
                .min(config.sensor_critical_c);
            let warning_threshold = config.sensor_warm_c.min(critical_threshold);
            push_temperature_candidate(
                &mut alerts,
                &format!("sensor:{}", sensor.id),
                &sensor.label,
                temp,
                warning_threshold,
                critical_threshold,
            );
        }
    }

    for battery in &metrics.battery.batteries {
        if let Some(capacity) = battery.capacity_percent {
            push_low_percent_candidate(
                &mut alerts,
                &format!("battery-low:{}", battery.name),
                &format!("Battery {}", battery.name),
                capacity,
                config.battery_low_percent,
            );
        }
        if let Some(health) = battery.health_percent {
            push_low_percent_candidate(
                &mut alerts,
                &format!("battery-health:{}", battery.name),
                &format!("Battery health {}", battery.name),
                health,
                config.battery_health_percent,
            );
        }
    }

    alerts
}

fn device_alerts(
    alerts: &mut Vec<AlertCandidate>,
    gpu: &crate::metrics::gpu::Gpu,
    config: &AlertConfig,
) {
    if let Some(temp) = gpu.temp {
        push_temperature_candidate(
            alerts,
            &format!("gpu-temp:{}", gpu.id),
            &format!("GPU {} ({})", gpu.name, gpu.id),
            temp,
            config.gpu_temperature_c,
            config.gpu_temperature_c + 10.,
        );
    }
    if let Some((used, total)) = gpu.vram.filter(|(_, t)| *t != 0) {
        push_percent_candidate(
            alerts,
            &format!("gpu-vram:{}", gpu.id),
            &format!("GPU VRAM {} ({})", gpu.name, gpu.id),
            used as f32 * 100. / total as f32,
            config.gpu_vram_percent,
        );
    }
}

fn push_percent_candidate(
    alerts: &mut Vec<AlertCandidate>,
    key: &str,
    label: &str,
    value: f32,
    threshold: f32,
) {
    if value >= threshold {
        alerts.push(AlertCandidate {
            key: key.to_string(),
            label: label.to_string(),
            value,
            threshold,
            unit: AlertUnit::Percent,
            severity: severity_for_percent(value, threshold),
        });
    }
}

fn push_low_percent_candidate(
    alerts: &mut Vec<AlertCandidate>,
    key: &str,
    label: &str,
    value: f32,
    threshold: f32,
) {
    if value <= threshold {
        alerts.push(AlertCandidate {
            key: key.to_string(),
            label: label.to_string(),
            value,
            threshold,
            unit: AlertUnit::Percent,
            severity: if value <= threshold / 2.0 {
                AlertSeverity::Critical
            } else {
                AlertSeverity::Warning
            },
        });
    }
}

fn push_temperature_candidate(
    alerts: &mut Vec<AlertCandidate>,
    key: &str,
    label: &str,
    value: f32,
    threshold: f32,
    critical_threshold: f32,
) {
    if value >= threshold {
        alerts.push(AlertCandidate {
            key: key.to_string(),
            label: label.to_string(),
            value,
            threshold,
            unit: AlertUnit::Celsius,
            severity: if value >= critical_threshold {
                AlertSeverity::Critical
            } else {
                AlertSeverity::Warning
            },
        });
    }
}

fn severity_for_percent(value: f32, threshold: f32) -> AlertSeverity {
    if value >= (threshold + 10.0).min(100.0) {
        AlertSeverity::Critical
    } else {
        AlertSeverity::Warning
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{severity_for_percent, AlertCandidate, AlertEngine, AlertSeverity, AlertUnit};

    #[test]
    fn percent_severity_promotes_above_threshold_margin() {
        assert_eq!(severity_for_percent(90.0, 85.0), AlertSeverity::Warning);
        assert_eq!(severity_for_percent(96.0, 85.0), AlertSeverity::Critical);
        assert_eq!(severity_for_percent(100.0, 95.0), AlertSeverity::Critical);
    }

    #[test]
    fn engine_waits_for_min_duration_and_clears_on_recovery() {
        let start = Instant::now();
        let mut engine = AlertEngine::new();
        let candidate = || {
            vec![AlertCandidate {
                key: "cpu".to_string(),
                label: "CPU".to_string(),
                value: 95.0,
                threshold: 90.0,
                unit: AlertUnit::Percent,
                severity: AlertSeverity::Warning,
            }]
        };

        assert!(engine.promote_candidates(candidate(), 10, start).is_empty());
        assert!(engine
            .promote_candidates(candidate(), 10, start + Duration::from_secs(9))
            .is_empty());
        assert_eq!(
            engine
                .promote_candidates(candidate(), 10, start + Duration::from_secs(10))
                .len(),
            1
        );

        assert!(engine
            .promote_candidates(Vec::new(), 10, start + Duration::from_secs(11))
            .is_empty());
        assert!(engine
            .promote_candidates(candidate(), 10, start + Duration::from_secs(12))
            .is_empty());
    }
}

#[cfg(test)]
mod load_tests {
    use super::*;
    use crate::metrics::process::SortField;
    use std::time::Duration;

    #[test]
    fn sustained_alerts_and_bookmarks_have_independent_clocks() {
        let mut tracker = LoadTracker::default();
        let mut config = AlertConfig {
            cpu_percent: 85.,
            memory_percent: 95.,
            min_duration_seconds: 1,
            ..Default::default()
        };
        for ms in (1000..=3500).step_by(500) {
            let [cpu, ram] = tracker.observe(ms, 1150, 85., 94., &config);
            assert_eq!(cpu.active, ms >= 2000);
            assert_eq!(cpu.bookmark, ms == 3000);
            assert_eq!(ram.onset, None);
        }
        let missing = tracker.observe(4000, 1150, f32::NAN, 0., &config);
        assert_eq!(missing[0].onset, None);
        config.enabled = false;
        for ms in (4500..=7000).step_by(500) {
            let [cpu, ram] = tracker.observe(ms, 1150, 85., 95., &config);
            assert!(!cpu.active && !ram.active);
            assert_eq!([cpu.bookmark, ram.bookmark], [ms == 6500; 2]);
        }
    }

    #[test]
    fn duplicate_and_old_samples_cannot_restart_an_episode() {
        let c = AlertConfig::default();
        let mut t = LoadTracker::default();
        t.observe(0, 1000, 95., 0., &c);
        t.observe(1000, 1000, 95., 0., &c);
        for ms in [1000, 999] {
            t.observe(ms, 1000, 0., 95., &c);
        }
        let [cpu, ram] = t.observe(2000, 1000, 95., 95., &c);
        assert_eq!(cpu.onset, Some(0));
        assert!(cpu.bookmark);
        assert_eq!(ram.onset, Some(2000));
        let [cpu, _] = t.observe(3001, 1000, 95., 95., &c);
        assert_eq!(cpu.onset, Some(3001));
        assert!(!cpu.bookmark);
    }

    #[test]
    fn api_load_alerts_keep_json_shape_and_restart_after_gap() {
        let mut metrics = SystemMetrics::new(false, SortField::Cpu, false);
        metrics.cpu.global_usage = 94.;
        metrics.memory.mem_usage_percent = 96.;
        let start = Instant::now();
        let config = AlertConfig::default();
        let mut engine = AlertEngine::new();
        for ms in (0..=10_000).step_by(500) {
            let alerts = engine.evaluate(&metrics, &config, start + Duration::from_millis(ms), 500);
            let loads: Vec<_> = alerts
                .iter()
                .filter(|a| matches!(a.key.as_str(), "cpu" | "memory"))
                .collect();
            if ms < 10_000 {
                assert!(loads.is_empty());
                continue;
            }
            assert_eq!(loads.len(), 2);
            assert_eq!(
                serde_json::to_value(loads[0]).unwrap(),
                serde_json::json!({
                    "key":"cpu","label":"CPU","value":94.0,"threshold":90.0,
                    "unit":"Percent","severity":"Warning","active_seconds":10
                })
            );
            assert_eq!(loads[1].key, "memory");
        }
        let after_gap = engine.evaluate(&metrics, &config, start + Duration::from_secs(15), 500);
        assert!(!after_gap
            .iter()
            .any(|a| matches!(a.key.as_str(), "cpu" | "memory")));
    }
}

#[test]
fn identical_gpu_models_have_independent_alerts_and_missing_vram_is_not_zero() {
    let mut candidates = vec![];
    let config = AlertConfig {
        gpu_vram_percent: 0.,
        ..Default::default()
    };
    for id in ["pci:a", "pci:b"] {
        let gpu = crate::metrics::gpu::Gpu {
            id: id.into(),
            name: "Twin".into(),
            temp: Some(95.),
            ..Default::default()
        };
        device_alerts(&mut candidates, &gpu, &config);
    }
    assert_eq!(candidates.len(), 2);
    assert_ne!(candidates[0].key, candidates[1].key);
}
