#![forbid(unsafe_code)]

use netrane_core::config::{BackendAvailability, Settings, select_backend};
use netrane_core::{CAPABILITIES, Platform, store};
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [] => help(),
        [command] => match command.as_str() {
            "help" | "--help" | "-h" => help(),
            "version" | "--version" | "-V" => {
                println!("netrane {}", env!("CARGO_PKG_VERSION"));
                ExitCode::SUCCESS
            }
            "capabilities" => {
                println!("platform: {}", Platform::current().name());
                println!("architecture: {}", std::env::consts::ARCH);
                for capability in CAPABILITIES {
                    println!("{}: {}", capability.name, capability.availability.name());
                }
                ExitCode::SUCCESS
            }
            "settings" => settings(&[]),
            _ => invalid(),
        },
        [command, rest @ ..] if command == "settings" => settings(rest),
        [command, rest @ ..] if command == "config" => config_command(rest),
        _ => invalid(),
    }
}

fn help() -> ExitCode {
    println!("Netrane\nUsage: netrane <capabilities|version|settings|config|help>");
    ExitCode::SUCCESS
}

fn invalid() -> ExitCode {
    eprintln!("Invalid arguments. Run netrane --help.");
    ExitCode::from(2)
}

fn settings(args: &[String]) -> ExitCode {
    let mut config = Settings::default();
    let mut backend_seen = false;
    for arg in args {
        match arg.as_str() {
            "--no-rollback" if config.rollback_on_failure => config.rollback_on_failure = false,
            "--driverless" if !config.driver_disabled => config.driver_disabled = true,
            value if !backend_seen => match value.parse() {
                Ok(backend) => {
                    config.backend = backend;
                    backend_seen = true;
                }
                Err(error) => {
                    eprintln!("{error}");
                    return ExitCode::from(2);
                }
            },
            _ => return invalid(),
        }
    }
    match select_backend(&config, BackendAvailability::default()) {
        Ok(decision) => {
            println!("schema: {}", config.schema_version);
            println!("requested-backend: {}", config.backend.name());
            println!("backend-decision: {}", decision.name());
            println!("rollback-on-failure: {}", config.rollback_on_failure);
            println!("driver-disabled: {}", config.driver_disabled);
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(2)
        }
    }
}

fn config_command(args: &[String]) -> ExitCode {
    let result = match args {
        [action, path] if action == "init" => {
            store::initialize(Path::new(path), &Settings::default())
        }
        [action, path] if action == "show" => store::load(Path::new(path)).and_then(|settings| {
            print!("{}", store::encode_for_path(Path::new(path), &settings)?);
            Ok(())
        }),
        [action, path] if action == "validate" => {
            store::load(Path::new(path)).map(|_| println!("valid configuration"))
        }
        [action, path, backend] if action == "set-backend" => {
            let path = Path::new(path);
            store::load(path).and_then(|mut settings| {
                settings.backend = backend.parse().map_err(std::io::Error::other)?;
                store::save(path, &settings)
            })
        }
        [action, path, value] if action == "set-driverless" || action == "set-rollback" => {
            let path = Path::new(path);
            store::load(path).and_then(|mut settings| {
                let enabled = value.parse::<bool>().map_err(std::io::Error::other)?;
                if action == "set-driverless" {
                    settings.driver_disabled = enabled;
                } else {
                    settings.rollback_on_failure = enabled;
                }
                store::save(path, &settings)
            })
        }
        _ => {
            eprintln!(
                "Usage: netrane config <init|show|validate|set-backend|set-driverless|set-rollback> <path> [value]"
            );
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("configuration: {error}");
            ExitCode::from(2)
        }
    }
}
