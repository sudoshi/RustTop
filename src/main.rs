mod alerts;
mod api;
mod builds;
mod config;
mod dashboard;
mod desktop;
mod export;
mod lan;
mod metrics;

use api::{run_api_server, ApiServerOptions};
use clap::{CommandFactory, FromArgMatches};
use config::{Cli, RuntimeOptions, RustTopConfig};
use export::{
    append_history_snapshot, history_path, write_csv_snapshot, write_incident_bundle,
    write_json_snapshot, SystemSnapshot,
};
use metrics::SystemMetrics;

fn main() -> iced::Result {
    let matches = Cli::command().get_matches();
    if matches.subcommand().is_some()
        && Cli::command().get_arguments().any(|arg| {
            let id = arg.get_id().as_str();
            id != "config"
                && matches.value_source(id) == Some(clap::parser::ValueSource::CommandLine)
        })
    {
        Cli::command()
            .error(
                clap::error::ErrorKind::ArgumentConflict,
                "Use only --config with agent or machines",
            )
            .exit();
    }
    let cli = Cli::from_arg_matches(&matches).unwrap_or_else(|e| e.exit());
    if let Some(action) = &cli.lan_command {
        let profile = lan::Profile::new(&RustTopConfig::resolve_path(cli.config.as_deref()));
        if let Err(e) = lan::execute(action, profile) {
            eprintln!("RustTop LAN: {e}");
            std::process::exit(1);
        }
        return Ok(());
    }
    if cli.summary {
        if let Err(error) = dashboard::summary::run(&cli) {
            if error.kind() != std::io::ErrorKind::BrokenPipe {
                eprintln!("Could not read summary: {error}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    if cli.measure_build.is_some() || !cli.compare_builds.is_empty() {
        match builds::run(&cli) {
            Ok(0) => return Ok(()),
            Ok(code) => std::process::exit(code),
            Err(e) => {
                eprintln!("Build measurement failed: {e}");
                std::process::exit(1);
            }
        }
    }
    if cli.replay.is_some() {
        // Archive launch must never inherit a configured API server or alerts.
        let runtime = RuntimeOptions::from_config_and_cli(
            RustTopConfig::default(),
            &cli,
            Some(RustTopConfig::resolve_path(cli.config.as_deref())),
        );
        return dashboard::run(&runtime, &cli);
    }
    let one_shot_mode = cli.export_json.is_some()
        || cli.export_csv.is_some()
        || cli.record_history
        || cli.incident_bundle.is_some();
    let api_mode = cli.api;
    let requested_config_path = RustTopConfig::resolve_path(cli.config.as_deref());
    let (config, config_path) = match RustTopConfig::load_or_create(cli.config.as_deref()) {
        Ok(config) => (config, Some(requested_config_path)),
        Err(error) => {
            eprintln!("{error}");
            if cli.config.is_some() || one_shot_mode || api_mode {
                std::process::exit(1);
            }
            eprintln!("Starting with defaults.");
            (RustTopConfig::default(), None)
        }
    };
    let runtime = RuntimeOptions::from_config_and_cli(config, &cli, config_path);

    if one_shot_mode {
        let mut metrics = SystemMetrics::new(
            runtime.export_gpu,
            runtime.default_sort.clone(),
            runtime.sort_ascending,
        );
        metrics.refresh();
        let snapshot = SystemSnapshot::from_metrics(&metrics, &runtime.alerts);
        let mut had_error = false;

        if let Some(path) = cli.export_json.as_deref() {
            if let Err(error) = write_json_snapshot(path, &snapshot) {
                eprintln!("{error}");
                had_error = true;
            }
        }

        if let Some(path) = cli.export_csv.as_deref() {
            if let Err(error) = write_csv_snapshot(path, &snapshot) {
                eprintln!("{error}");
                had_error = true;
            }
        }

        if cli.record_history {
            let path = history_path(runtime.history.path.as_deref());
            if let Err(error) =
                append_history_snapshot(&path, &snapshot, runtime.history.retention_samples)
            {
                eprintln!("{error}");
                had_error = true;
            }
        }

        if let Some(path) = cli.incident_bundle.as_deref() {
            let history_path = history_path(runtime.history.path.as_deref());
            if let Err(error) = write_incident_bundle(path, &snapshot, Some(history_path.as_path()))
            {
                eprintln!("{error}");
                had_error = true;
            }
        }

        if had_error {
            std::process::exit(1);
        }

        return Ok(());
    }

    if api_mode || (runtime.api.enabled && !cli.lan) {
        let address = cli.api_addr.as_deref().unwrap_or(&runtime.api.address);
        let token = cli.api_token.clone().or_else(|| runtime.api.token.clone());
        let options = match ApiServerOptions::from_parts(address, token) {
            Ok(options) => options,
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(1);
            }
        };

        if let Err(error) = run_api_server(options, runtime) {
            eprintln!("{error}");
            std::process::exit(1);
        }

        return Ok(());
    }

    dashboard::run(&runtime, &cli)
}
