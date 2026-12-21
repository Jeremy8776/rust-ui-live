use super::Preview;
use crate::dev::{diagnostics, events::shown};
use std::{
    fs::File,
    io::{BufRead, BufReader},
    path::PathBuf,
    process::{Command, Stdio},
};
impl Preview {
    pub fn build(&mut self) -> Result<bool, String> {
        self.built = None;
        let path = self.options.run_dir.join("build.log");
        let log = File::create(&path).map_err(|e| e.to_string())?;
        println!("Building {} with Cargo (-j 8)...", self.options.package);
        let mut command = Command::new("cargo");
        command.arg("build");
        if let Some(features) = &self.options.features {
            command.arg("--features").arg(features);
        }
        let status = command
            .current_dir(
                self.options
                    .manifest
                    .parent()
                    .ok_or("Manifest has no parent")?,
            )
            .args([
                "--locked",
                "-j",
                "8",
                "--message-format=json-render-diagnostics",
                "--manifest-path",
            ])
            .arg(&self.options.manifest)
            .arg("--package")
            .arg(&self.options.package)
            .arg("--bin")
            .arg(&self.options.binary)
            .stdout(Stdio::from(log.try_clone().map_err(|e| e.to_string())?))
            .stderr(Stdio::from(log))
            .status()
            .map_err(|e| format!("Cannot start Cargo: {e}"))?;
        if !status.success() {
            let text = std::fs::read(&path).map_err(|e| e.to_string())?;
            println!(
                "\n{}\n\nFull build log: {}",
                diagnostics::errors(&String::from_utf8_lossy(&text)),
                shown(&path)
            );
            return Ok(false);
        }
        let mut executable = None;
        for line in BufReader::new(File::open(&path).map_err(|e| e.to_string())?).lines() {
            if let Ok(value) =
                serde_json::from_str::<serde_json::Value>(&line.map_err(|e| e.to_string())?)
                && value["reason"] == "compiler-artifact"
                && value["target"]["name"] == self.options.binary
                && let Some(path) = value["executable"].as_str()
            {
                executable = Some(PathBuf::from(path));
            }
        }
        self.built =
            Some(executable.ok_or("Cargo succeeded but did not report the requested executable")?);
        Ok(true)
    }
}
