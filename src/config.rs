use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use clap::Parser;
use serde::{Deserialize, Serialize};

use crate::metrics::process::SortField;

const DEFAULT_REFRESH_INTERVAL_MS: u64 = 500;
const MIN_REFRESH_INTERVAL_MS: u64 = 250;
const MAX_REFRESH_INTERVAL_MS: u64 = 60_000;

#[derive(Debug, Clone, Parser)]
#[command(author, version, about)]
pub struct Cli {
    #[command(subcommand)]
    pub lan_command: Option<crate::lan::Command>,

    /// Open the read-only local network view. Does not enable sharing.
    #[arg(long, conflicts_with_all=["mini","replay","summary","api","export_json","export_csv","record_history","incident_bundle","measure_build","compare_builds"])]
    pub lan: bool,

    /// Accepted for launchers written for 0.4.0. The dashboard is the only interface.
    #[arg(long, hide = true)]
    pub dashboard: bool,

    /// Open a saved recording offline, without live sampling or process actions.
    #[arg(long, value_name="FILE", conflicts_with_all=["api", "export_json", "export_csv", "record_history", "incident_bundle"])]
    pub replay: Option<PathBuf>,

    /// Print a plain-text sample, or the last sample of --replay, and exit.
    #[arg(long, conflicts_with_all=["api", "export_json", "export_csv", "record_history", "incident_bundle", "measure_build", "compare_builds"])]
    pub summary: bool,

    /// Measure the command after -- and save a new aggregate JSON report.
    #[arg(long, value_name="REPORT", requires="command", conflicts_with_all=["api", "replay", "export_json", "export_csv", "record_history", "incident_bundle", "compare_builds"])]
    pub measure_build: Option<PathBuf>,

    /// Compare two build reports offline and print JSON.
    #[arg(long, num_args=2, value_names=["BASELINE","CANDIDATE"], conflicts_with_all=["api", "replay", "export_json", "export_csv", "record_history", "incident_bundle"])]
    pub compare_builds: Vec<PathBuf>,

    /// Executable and arguments for --measure-build. No shell is implied.
    #[arg(last=true, requires="measure_build", num_args=1..)]
    pub command: Vec<std::ffi::OsString>,

    /// Open the dashboard in Mini mode.
    #[arg(long)]
    pub mini: bool,

    /// Disable animated gauge transitions.
    #[arg(long)]
    pub reduce_motion: bool,

    /// Path to a RustTop TOML config file.
    #[arg(long, global = true)]
    pub config: Option<PathBuf>,

    /// Refresh interval in milliseconds.
    #[arg(long, value_name = "MS")]
    pub interval: Option<u64>,

    /// Group processes by recognized Linux container cgroups in the live inspector.
    #[cfg(target_os = "linux")]
    #[arg(long, conflicts_with_all=["api", "replay", "export_json", "export_csv", "record_history", "incident_bundle", "measure_build", "compare_builds"])]
    #[arg(conflicts_with = "summary")]
    pub containers: bool,

    /// Disable GPU collection.
    #[arg(long)]
    pub no_gpu: bool,

    /// Use an opaque backdrop instead of transparent gaps between panels.
    #[arg(long)]
    pub opaque: bool,

    /// Set the opacity of the gaps between panels (0.25 to 1.0).
    #[arg(long, value_name = "ALPHA")]
    pub opacity: Option<f32>,

    /// Write one system snapshot as JSON and exit.
    #[arg(long, value_name = "PATH")]
    pub export_json: Option<PathBuf>,

    /// Write one summary snapshot as CSV and exit.
    #[arg(long, value_name = "PATH")]
    pub export_csv: Option<PathBuf>,

    /// Append one system snapshot to JSONL history and exit.
    #[arg(long)]
    pub record_history: bool,

    /// Write an incident bundle directory and exit.
    #[arg(long, value_name = "DIR")]
    pub incident_bundle: Option<PathBuf>,

    /// Start the local HTTP API in headless mode.
    #[arg(long)]
    pub api: bool,

    /// Address for --api, for example 127.0.0.1:9977.
    #[arg(long, value_name = "ADDR")]
    pub api_addr: Option<String>,

    /// Bearer token required by API data endpoints.
    #[arg(long, value_name = "TOKEN")]
    pub api_token: Option<String>,
}

#[derive(Debug, Clone)]
pub struct RuntimeOptions {
    pub refresh_interval: Duration,
    /// GPU collection for exports and the API, which also honor `[panels] gpu`.
    pub export_gpu: bool,
    pub gpu_allowed: bool,
    pub history: HistoryConfig,
    pub alerts: AlertConfig,
    pub api: ApiConfig,
    pub default_sort: SortField,
    pub sort_ascending: bool,
    pub config_path: Option<PathBuf>,
}

impl RuntimeOptions {
    pub fn from_config_and_cli(
        config: RustTopConfig,
        cli: &Cli,
        config_path: Option<PathBuf>,
    ) -> Self {
        let interval_ms = cli
            .interval
            .unwrap_or(config.refresh.interval_ms)
            .clamp(MIN_REFRESH_INTERVAL_MS, MAX_REFRESH_INTERVAL_MS);

        let gpu_allowed = !cli.no_gpu;

        Self {
            refresh_interval: Duration::from_millis(interval_ms),
            export_gpu: gpu_allowed && config.panels.gpu,
            gpu_allowed,
            history: config.history.clone(),
            alerts: config.alerts.clone(),
            api: config.api.clone(),
            default_sort: parse_sort_field(&config.process_table.default_sort),
            sort_ascending: config.process_table.sort_ascending,
            config_path,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RustTopConfig {
    pub refresh: RefreshConfig,
    pub panels: PanelConfig,
    pub history: HistoryConfig,
    pub alerts: AlertConfig,
    pub api: ApiConfig,
    pub process_table: ProcessTableConfig,
}

impl RustTopConfig {
    pub fn load_or_create(path: Option<&Path>) -> Result<Self, ConfigError> {
        let path = Self::resolve_path(path);
        if path.exists() {
            return Self::load_from_path(&path);
        }

        let config = Self::default();
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            fs::create_dir_all(parent).map_err(|source| ConfigError::CreateDir {
                path: parent.to_path_buf(),
                source,
            })?;
        }

        config.write_to_path(&path)?;
        Ok(config)
    }

    pub fn resolve_path(path: Option<&Path>) -> PathBuf {
        path.map(PathBuf::from).unwrap_or_else(default_config_path)
    }

    pub fn load_from_path(path: &Path) -> Result<Self, ConfigError> {
        let content = fs::read_to_string(path).map_err(|source| ConfigError::Read {
            path: path.to_path_buf(),
            source,
        })?;
        toml::from_str(&content).map_err(|source| ConfigError::Parse {
            path: path.to_path_buf(),
            source: Box::new(source),
        })
    }

    pub fn write_to_path(&self, path: &Path) -> Result<(), ConfigError> {
        let content = toml::to_string_pretty(self).map_err(ConfigError::Serialize)?;
        fs::write(path, content).map_err(|source| ConfigError::Write {
            path: path.to_path_buf(),
            source,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RefreshConfig {
    pub interval_ms: u64,
}

impl Default for RefreshConfig {
    fn default() -> Self {
        Self {
            interval_ms: DEFAULT_REFRESH_INTERVAL_MS,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelConfig {
    pub gpu: bool,
}

impl Default for PanelConfig {
    fn default() -> Self {
        Self { gpu: true }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ProcessTableConfig {
    pub default_sort: String,
    pub sort_ascending: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HistoryConfig {
    pub path: Option<PathBuf>,
    pub retention_samples: usize,
}

impl Default for HistoryConfig {
    fn default() -> Self {
        Self {
            path: None,
            retention_samples: 1_440,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ApiConfig {
    pub enabled: bool,
    pub address: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
}

impl Default for ApiConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            address: "127.0.0.1:9977".to_string(),
            token: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AlertConfig {
    pub enabled: bool,
    pub desktop_notifications: bool,
    pub min_duration_seconds: u64,
    pub cpu_percent: f32,
    pub memory_percent: f32,
    pub swap_percent: f32,
    #[serde(alias = "disk_percent")]
    pub disk_used_percent: f32,
    pub sensor_warm_c: f32,
    #[serde(alias = "temperature_celsius")]
    pub sensor_critical_c: f32,
    pub gpu_temperature_c: f32,
    pub gpu_vram_percent: f32,
    pub battery_low_percent: f32,
    pub battery_health_percent: f32,
}

impl Default for AlertConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            desktop_notifications: false,
            min_duration_seconds: 10,
            cpu_percent: 90.0,
            memory_percent: 90.0,
            swap_percent: 50.0,
            disk_used_percent: 90.0,
            sensor_warm_c: 75.0,
            sensor_critical_c: 90.0,
            gpu_temperature_c: 85.0,
            gpu_vram_percent: 90.0,
            battery_low_percent: 15.0,
            battery_health_percent: 70.0,
        }
    }
}

impl Default for ProcessTableConfig {
    fn default() -> Self {
        Self {
            default_sort: "cpu".to_string(),
            sort_ascending: false,
        }
    }
}

#[derive(Debug)]
pub enum ConfigError {
    CreateDir {
        path: PathBuf,
        source: std::io::Error,
    },
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    Write {
        path: PathBuf,
        source: std::io::Error,
    },
    Parse {
        path: PathBuf,
        source: Box<toml::de::Error>,
    },
    Serialize(toml::ser::Error),
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConfigError::CreateDir { path, source } => {
                write!(
                    f,
                    "failed to create config directory {}: {source}",
                    path.display()
                )
            }
            ConfigError::Read { path, source } => {
                write!(f, "failed to read config {}: {source}", path.display())
            }
            ConfigError::Write { path, source } => {
                write!(f, "failed to write config {}: {source}", path.display())
            }
            ConfigError::Parse { path, source } => {
                write!(f, "failed to parse config {}: {source}", path.display())
            }
            ConfigError::Serialize(source) => write!(f, "failed to serialize config: {source}"),
        }
    }
}

impl std::error::Error for ConfigError {}

pub fn default_config_path() -> PathBuf {
    if cfg!(target_os = "windows") {
        if let Some(appdata) = env::var_os("APPDATA") {
            return PathBuf::from(appdata).join("RustTop").join("config.toml");
        }
    } else if cfg!(target_os = "macos") {
        if let Some(home) = env::var_os("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("RustTop")
                .join("config.toml");
        }
    } else if let Some(config_home) = env::var_os("XDG_CONFIG_HOME") {
        return PathBuf::from(config_home)
            .join("rust_top")
            .join("config.toml");
    } else if let Some(home) = env::var_os("HOME") {
        return PathBuf::from(home)
            .join(".config")
            .join("rust_top")
            .join("config.toml");
    }

    PathBuf::from("rust_top_config.toml")
}

fn parse_sort_field(value: &str) -> SortField {
    match value.to_ascii_lowercase().as_str() {
        "pid" => SortField::Pid,
        "name" => SortField::Name,
        "memory" | "mem" => SortField::Memory,
        "status" => SortField::Status,
        _ => SortField::Cpu,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_overrides_refresh_interval_and_gpu_collection() {
        let config = RustTopConfig::default();
        let cli = Cli::parse_from(["rust_top", "--interval", "1000", "--no-gpu"]);

        let runtime = RuntimeOptions::from_config_and_cli(config, &cli, None);

        assert_eq!(runtime.refresh_interval, Duration::from_millis(1_000));
        assert!(!runtime.export_gpu);
        assert!(!runtime.gpu_allowed);
    }

    #[test]
    fn refresh_interval_is_clamped() {
        let config = RustTopConfig::default();
        let cli = Cli::parse_from(["rust_top", "--interval", "1"]);

        let runtime = RuntimeOptions::from_config_and_cli(config, &cli, None);

        assert_eq!(
            runtime.refresh_interval,
            Duration::from_millis(MIN_REFRESH_INTERVAL_MS)
        );
    }

    #[test]
    fn config_toml_maps_fields_and_ignores_retired_classic_settings() {
        let config: RustTopConfig = toml::from_str(
            r#"
            [refresh]
            interval_ms = 750

            [panels]
            gpu = false
            network = false
            sensors = false

            [window]
            width = 1440.0
            height = 900.0

            [process_table]
            default_sort = "memory"
            sort_ascending = true
            saved_filters = ["rust", "cpu>50"]
            columns = ["name", "cpu", "memory"]

            [appearance]
            theme = "nord"
            layout_preset = "minimal"
            compact_mode = true
            transparent_background = false
            window_opacity = 0.65
            split_ratio = "left-wide"
            contracted_panels = ["cores"]
            docked_panels = ["gpu", "network"]

            [history]
            enabled = true
            interval_seconds = 30
            retention_samples = 12

            [alerts]
            enabled = true
            desktop_notifications = false
            min_duration_seconds = 5
            cpu_percent = 91.0
            memory_percent = 92.0
            swap_percent = 60.0
            disk_used_percent = 93.0
            sensor_warm_c = 70.0
            sensor_critical_c = 89.0
            gpu_temperature_c = 84.0
            gpu_vram_percent = 88.0
            battery_low_percent = 20.0
            battery_health_percent = 75.0

            [api]
            enabled = true
            address = "127.0.0.1:9999"
            token = "local-token"
            "#,
        )
        .expect("valid config");

        assert_eq!(config.refresh.interval_ms, 750);
        assert!(!config.panels.gpu);
        assert_eq!(
            parse_sort_field(&config.process_table.default_sort),
            SortField::Memory
        );
        assert!(config.process_table.sort_ascending);
        assert_eq!(config.history.retention_samples, 12);
        assert!(config.alerts.enabled);
        assert!(!config.alerts.desktop_notifications);
        assert_eq!(config.alerts.min_duration_seconds, 5);
        assert_eq!(config.alerts.cpu_percent, 91.0);
        assert_eq!(config.alerts.memory_percent, 92.0);
        assert_eq!(config.alerts.swap_percent, 60.0);
        assert_eq!(config.alerts.disk_used_percent, 93.0);
        assert_eq!(config.alerts.sensor_warm_c, 70.0);
        assert_eq!(config.alerts.sensor_critical_c, 89.0);
        assert_eq!(config.alerts.gpu_temperature_c, 84.0);
        assert_eq!(config.alerts.gpu_vram_percent, 88.0);
        assert_eq!(config.alerts.battery_low_percent, 20.0);
        assert_eq!(config.alerts.battery_health_percent, 75.0);
        assert!(config.api.enabled);
        assert_eq!(config.api.address, "127.0.0.1:9999");
        assert_eq!(config.api.token.as_deref(), Some("local-token"));
    }

    #[test]
    fn alert_config_accepts_legacy_threshold_names() {
        let config: RustTopConfig = toml::from_str(
            r#"
            [alerts]
            disk_percent = 94.0
            temperature_celsius = 86.0
            "#,
        )
        .expect("legacy alert config");

        assert_eq!(config.alerts.disk_used_percent, 94.0);
        assert_eq!(config.alerts.sensor_critical_c, 86.0);
    }

    #[test]
    fn panel_config_disables_gpu_for_exports_only() {
        let config = RustTopConfig {
            panels: PanelConfig { gpu: false },
            ..RustTopConfig::default()
        };
        let runtime =
            RuntimeOptions::from_config_and_cli(config, &Cli::parse_from(["rust_top"]), None);

        assert!(!runtime.export_gpu);
        assert!(runtime.gpu_allowed);
    }

    #[test]
    fn dashboard_flag_is_still_accepted_and_classic_is_gone() {
        assert!(Cli::try_parse_from(["rust_top", "--dashboard", "--mini"]).is_ok());
        assert!(Cli::try_parse_from(["rust_top", "--classic"]).is_err());
    }

    #[test]
    fn load_or_create_writes_missing_config() {
        let dir = env::temp_dir().join(format!(
            "rust_top_config_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock after epoch")
                .as_nanos()
        ));
        let path = dir.join("config.toml");

        let config = RustTopConfig::load_or_create(Some(&path)).expect("config created");

        assert_eq!(config.refresh.interval_ms, DEFAULT_REFRESH_INTERVAL_MS);
        assert!(path.exists());

        let _ = fs::remove_dir_all(dir);
    }
}
