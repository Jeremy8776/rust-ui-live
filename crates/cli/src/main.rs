use rust_ui_live_core::{Operation, call};
use std::{collections::BTreeMap, path::PathBuf};

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_else(|| "--help".into());
    if command == "dev" {
        return dev::run(args.collect());
    }
    if command == "frame" {
        return frame::run(args);
    }
    if command == "promote" {
        if !promote::run(args)? {
            std::process::exit(1);
        }
        return Ok(());
    }
    let operation = match command.as_str() {
        "inspect" | "status" => Operation::Inspect,
        "describe" => Operation::Describe,
        "preview" => Operation::Preview,
        "save" => Operation::Save,
        "undo" => Operation::Undo,
        "revert" => Operation::Revert,
        "close" => Operation::Close,
        "--help" | "-h" => {
            println!(
                "Rust UI Live\n\nCommands: dev, frame, promote, inspect, describe, preview, undo, revert, save, close\n\nRun `rust-ui-live dev --help` for the native Rust source watcher.\n\n--session PATH   Local session manifest from a running app\n--revision N     Expected revision (required for edits)\n--set ID=VALUE   Preview property; repeat for an atomic batch\n\nExample: rust-ui-live preview --session .local/session.json --revision 1 --set sidebar_width=200\nAll editing responses are JSON. A rejected operation exits with code 1; usage/connection errors exit 2."
            );
            return Ok(());
        }
        _ => return Err(format!("Unknown command '{command}'; use --help")),
    };
    let mut session = None;
    let mut revision = None;
    let mut changes = BTreeMap::new();
    while let Some(flag) = args.next() {
        let value = args.next().ok_or_else(|| format!("{flag} needs a value"))?;
        match flag.as_str() {
            "--session" => session = Some(PathBuf::from(value)),
            "--revision" => revision = Some(value.parse::<u64>().map_err(|e| e.to_string())?),
            "--set" => {
                let (id, text) = value.split_once('=').ok_or("--set requires ID=VALUE")?;
                if changes.contains_key(id) {
                    return Err(format!("Duplicate --set property '{id}'"));
                }
                changes.insert(
                    id.to_owned(),
                    serde_json::from_str(text)
                        .unwrap_or_else(|_| serde_json::Value::String(text.into())),
                );
            }
            _ => return Err(format!("Unknown option '{flag}'")),
        }
    }
    if !matches!(operation, Operation::Inspect | Operation::Describe) && revision.is_none() {
        return Err("--revision is required for edits; inspect first".into());
    }
    if matches!(operation, Operation::Preview) && changes.is_empty() {
        return Err("preview needs at least one --set ID=VALUE".into());
    }
    if !matches!(operation, Operation::Preview) && !changes.is_empty() {
        return Err("--set is only valid with preview".into());
    }
    let response = call(
        &session.ok_or("--session is required")?,
        operation,
        revision,
        changes,
    )?;
    println!(
        "{}",
        serde_json::to_string_pretty(&response).map_err(|e| e.to_string())?
    );
    if !response.ok {
        std::process::exit(1);
    }
    Ok(())
}
mod dev;
mod frame;
mod promote;
