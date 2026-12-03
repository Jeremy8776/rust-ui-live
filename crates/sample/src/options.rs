use std::path::PathBuf;

#[derive(Clone)]
pub struct Options {
    pub path: PathBuf,
    pub watch: bool,
    pub status_path: Option<PathBuf>,
    pub session_path: Option<PathBuf>,
    pub restore_path: Option<PathBuf>,
}

impl Options {
    pub fn parse(default: PathBuf) -> Result<Option<Self>, String> {
        let mut options = Self {
            path: default,
            watch: true,
            status_path: None,
            session_path: None,
            restore_path: None,
        };
        let mut args = std::env::args().skip(1);
        while let Some(flag) = args.next() {
            match flag.as_str() {
                "--describe" => {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&crate::schema()).map_err(|e| e.to_string())?
                    );
                    return Ok(None);
                }
                "--help" | "-h" => {
                    println!(
                        "Rust UI Live preview\n\n--config PATH       Live settings file\n--session PATH      Create a local direct-control manifest (parent must exist)\n--status-file PATH  Optional app layout/view status\n--restore-state PATH  Restore sample input from previous status\n--describe          Print registered properties without a window\n--no-watch          Load once; editing commands still check disk conflicts\n\nSave settings to update live. Rust source edits still need compilation."
                    );
                    return Ok(None);
                }
                "--no-watch" => options.watch = false,
                "--config" | "--session" | "--status-file" | "--restore-state" => {
                    let path =
                        PathBuf::from(args.next().ok_or_else(|| format!("{flag} needs a path"))?);
                    match flag.as_str() {
                        "--config" => options.path = path,
                        "--session" => options.session_path = Some(path),
                        "--status-file" => options.status_path = Some(path),
                        _ => options.restore_path = Some(path),
                    }
                }
                _ => return Err(format!("Unknown option '{flag}'; use --help")),
            }
        }
        for path in [&options.status_path, &options.session_path]
            .into_iter()
            .flatten()
        {
            if std::path::absolute(path).ok() == std::path::absolute(&options.path).ok() {
                return Err("Settings and output files must be different".into());
            }
        }
        if let (Some(a), Some(b)) = (&options.status_path, &options.session_path)
            && std::path::absolute(a).ok() == std::path::absolute(b).ok()
        {
            return Err("Session and status files must be different".into());
        }
        Ok(Some(options))
    }
}
