use std::env::Args;
use std::{env, path::PathBuf, process::ExitCode};
use crate::config::load_file;
use crate::state::VersionStore;
use versioning_api::{render, NumericVersion, RenderFormat, VersionState};

mod config;
mod state;

fn main() -> ExitCode {
    let mut args: Args = env::args();

    args.next();

    let Some(config_path) = args.next() else {
        print_usage();
        return ExitCode::from(2);
    };

    if matches!(config_path.as_str(), "--help" | "-h") {
        print_usage();
        return ExitCode::SUCCESS;
    }

    let config_path: PathBuf = PathBuf::from(config_path);

    let command = args.next();

    if matches!(command.as_deref(), Some("--help" | "-h")) {
        print_usage();
        return ExitCode::SUCCESS;
    }

    let config = match load_file(&config_path) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("configuration error: {error}");
            return ExitCode::from(1);
        }
    };

    let root = config_path
        .parent()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let store = VersionStore::new(root);
    let current = match store.read(&config) {
        Ok(state) => state,
        Err(error) => {
            eprintln!("read error: {error}");
            return ExitCode::from(1);
        }
    };

    let Some(command) = command else {
        println!("{}", current.value());
        return ExitCode::SUCCESS;
    };

    let result = match command.as_str() {
        "--release" => Ok(VersionState { snapshot: false, ..current }),
        "--bump" => {
            let Some(component) = args.next() else {
                return usage_error("missing bump component");
            };
            current
                .numeric
                .bump(&component)
                .map(|numeric| VersionState { numeric, snapshot: true, ..current })
                .map_err(|error| error.to_string())
        }
        "--phase" => {
            let Some(target) = args.next() else {
                return usage_error("missing phase id");
            };
            let force = args.next().as_deref() == Some("--force");
            let phase_id = if target == "next" {
                let Some(next) = current.phase.next_phase_id.as_deref() else {
                    return usage_error("current phase has no next phase");
                };
                next
            } else {
                target.as_str()
            };
            if target != "next" && !force && Some(phase_id) != current.phase.next_phase_id.as_deref() {
                return usage_error("entering a non-next phase requires --force");
            }
            config
                .phase(phase_id)
                .cloned()
                .map(|phase| VersionState {
                    phase,
                    numeric: NumericVersion::new(1, 0, 0),
                    snapshot: true
                })
                .ok_or_else(|| format!("unknown phase: {phase_id}"))
        }
        "--format" => {
            let Some(format) = args.next() else {
                return usage_error("missing format");
            };
            match format.as_str() {
                "display" => {
                    println!("{}", render(&current, RenderFormat::Display));
                    return ExitCode::SUCCESS;
                }
                "file" => {
                    println!("{}", render(&current, RenderFormat::File));
                    return ExitCode::SUCCESS;
                }
                _ => return usage_error("format must be display or file"),
            }
        }
        "--string" => {
            let Some(component) = args.next() else {
                return usage_error("missing component");
            };
            match current.component(&component) {
                Ok(value) => {
                    println!("{value}");
                    return ExitCode::SUCCESS;
                }
                Err(error) => return usage_error(&error),
            }
        }
        "--set" => {
            let (Some(phase_id), Some(version), Some(snapshot)) =
                (args.next(), args.next(), args.next())
            else {
                return usage_error("usage: --set <phase-id> <version> <true|false>");
            };
            let phase = match config.phase(&phase_id).cloned() {
                Some(phase) => phase,
                None => return usage_error(&format!("unknown phase: {phase_id}")),
            };
            let numeric = match version.parse::<NumericVersion>() {
                Ok(numeric) => numeric,
                Err(error) => return usage_error(&error),
            };
            let snapshot = match snapshot.parse::<bool>() {
                Ok(snapshot) => snapshot,
                Err(_) => return usage_error("snapshot must be true or false"),
            };
            Ok(VersionState { phase, numeric, snapshot })
        }
        _ => return usage_error(&format!("unknown option: {command}")),
    };

    match result {
        Ok(state) => match store.write(&config, &state) {
            Ok(()) => {
                println!("{}", state.value());
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("write error: {error}");
                ExitCode::from(1)
            }
        },
        Err(error) => usage_error(&error),
    }
}

fn print_usage() {
    eprintln!("usage: versioning-tool <config.xml> [option] [args...]");
    eprintln!("options: --release");
    eprintln!("         --phase <id|next> [--force]");
    eprintln!("         --bump <major|minor|patch>");
    eprintln!("         --format <display|file> | --string <component>");
    eprintln!("         --set <phase-id> <version> <true|false>");
    eprintln!("         --help");
}

fn usage_error(message: &str) -> ExitCode {
    eprintln!("{message}");
    print_usage();
    ExitCode::from(2)
}
