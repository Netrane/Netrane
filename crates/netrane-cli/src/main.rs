#![forbid(unsafe_code)]

use netrane_core::{CAPABILITIES, Platform};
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
            _ => invalid(),
        },
        _ => invalid(),
    }
}

fn help() -> ExitCode {
    println!("Netrane\nUsage: netrane <capabilities|version|help>");
    ExitCode::SUCCESS
}

fn invalid() -> ExitCode {
    eprintln!("Invalid arguments. Run netrane --help.");
    ExitCode::from(2)
}
