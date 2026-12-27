use rust_ui_live_core::{Operation, call};
use std::{collections::BTreeMap, path::PathBuf};

const HELP: &str = "Rust UI Live\n\nCommands: dev, frame, boundaries, inspect, describe, preview, undo, revert, save, close\n\nRun `rust-ui-live dev --help` for the native Rust source watcher.\nRun `rust-ui-live --version` for the version.\n\n--session PATH   Local session manifest from a running app\n--revision N     Expected revision (required for edits)\n--set ID=VALUE   Preview property; repeat for an atomic batch\n\nExample: rust-ui-live preview --session .local/session.json --revision 1 --set sidebar_width=200\nAll editing responses are JSON. A rejected operation exits with code 1; usage/connection errors exit 2.";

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
    if command == "boundaries" {
        return boundaries::run(args);
    }
    let request = match parse(&command, args)? {
        Parsed::Text(text) => {
            println!("{text}");
            return Ok(());
        }
        Parsed::Request(request) => request,
    };
    let response = call(
        &request.session,
        request.operation,
        request.revision,
        request.changes,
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

#[derive(Debug)]
struct Request {
    session: PathBuf,
    operation: Operation,
    revision: Option<u64>,
    changes: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug)]
enum Parsed {
    /// Help or the version: print it and stop.
    Text(String),
    Request(Request),
}

fn parse(command: &str, mut args: impl Iterator<Item = String>) -> Result<Parsed, String> {
    let operation = match command {
        "inspect" | "status" => Operation::Inspect,
        "describe" => Operation::Describe,
        "preview" => Operation::Preview,
        "save" => Operation::Save,
        "undo" => Operation::Undo,
        "revert" => Operation::Revert,
        "close" => Operation::Close,
        "--help" | "-h" => return Ok(Parsed::Text(HELP.into())),
        "--version" | "-V" => {
            let version = concat!(env!("CARGO_PKG_NAME"), " ", env!("CARGO_PKG_VERSION"));
            return Ok(Parsed::Text(version.into()));
        }
        _ => return Err(format!("Unknown command '{command}'; use --help")),
    };
    let mut session = None;
    let mut revision = None;
    let mut changes = BTreeMap::new();
    while let Some(flag) = args.next() {
        if flag == "--help" || flag == "-h" {
            return Ok(Parsed::Text(HELP.into()));
        }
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
    Ok(Parsed::Request(Request {
        session: session.ok_or("--session is required")?,
        operation,
        revision,
        changes,
    }))
}
mod boundaries;
mod dev;
mod frame;

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(command: &str, args: &[&str]) -> Result<Parsed, String> {
        super::parse(command, args.iter().map(|arg| arg.to_string()))
    }

    #[test]
    fn every_editing_command_prints_help_wherever_the_flag_is() {
        for command in [
            "inspect", "status", "describe", "preview", "save", "undo", "revert", "close",
        ] {
            for args in [&["--help"][..], &["-h"], &["--session", "a.json", "--help"]] {
                let parsed = parse(command, args).unwrap();
                assert!(matches!(parsed, Parsed::Text(text) if text == HELP));
            }
        }
        assert!(matches!(parse("--help", &[]), Ok(Parsed::Text(_))));
    }

    #[test]
    fn the_version_names_the_package() {
        for flag in ["--version", "-V"] {
            let expected = format!("rust-ui-live {}", env!("CARGO_PKG_VERSION"));
            assert!(matches!(parse(flag, &[]), Ok(Parsed::Text(text)) if text == expected));
        }
    }

    #[test]
    fn edits_need_a_session_and_a_revision_and_read_their_values_as_json_or_text() {
        let edit = ["--session", "a.json", "--revision", "3"];
        let set = ["--set", "width=200", "--set", "title=Hello"];
        let Ok(Parsed::Request(request)) = parse("preview", &[edit, set].concat()) else {
            panic!("a complete preview is a request");
        };
        assert_eq!(request.session, PathBuf::from("a.json"));
        assert_eq!(request.revision, Some(3));
        assert_eq!(request.changes["width"], 200);
        assert_eq!(request.changes["title"], "Hello");

        let error = |command, args: &[&str]| parse(command, args).unwrap_err();
        assert!(error("save", &edit[..2]).contains("--revision is required"));
        assert_eq!(error("save", &edit[2..]), "--session is required");
        assert_eq!(error("inspect", &["--session"]), "--session needs a value");
        assert!(error("preview", &edit).contains("at least one --set"));
        assert!(error("bogus", &[]).contains("Unknown command"));
    }
}
