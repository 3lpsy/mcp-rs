//! CLI emitting `uishot` JSON fixtures for `mcp-rs`.

use std::env;
use std::process::ExitCode;

use mcp_ui_fixtures::{bundle, scenario, scenario_names};

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.as_slice() {
        [] => print_json(&bundle()),
        [flag] if flag == "--all" => print_json(&bundle()),
        [flag] if flag == "--list" => {
            for name in scenario_names() {
                println!("{name}");
            }
            ExitCode::SUCCESS
        }
        [flag] if flag == "--help" || flag == "-h" => {
            println!("usage: mcp-ui-fixtures [--all | --list | --scenario <name>]");
            ExitCode::SUCCESS
        }
        [flag, name] if flag == "--scenario" => match scenario(name) {
            Some(entry) => print_json(&entry),
            None => {
                eprintln!(
                    "unknown scenario '{name}'; available: {}",
                    scenario_names().join(", ")
                );
                ExitCode::FAILURE
            }
        },
        _ => {
            eprintln!("usage: mcp-ui-fixtures [--all | --list | --scenario <name>]");
            ExitCode::FAILURE
        }
    }
}

fn print_json<T: serde::Serialize>(value: &T) -> ExitCode {
    match serde_json::to_string_pretty(value) {
        Ok(json) => {
            println!("{json}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("failed to serialize fixtures: {error}");
            ExitCode::FAILURE
        }
    }
}
