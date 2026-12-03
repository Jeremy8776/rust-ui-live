//! Which workspace package owns a file, and which packages depend on it.
//!
//! Reads `cargo metadata --no-deps` output. Only path dependencies between workspace members
//! count; directories are compared as given, so callers pass normalised paths.
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub struct Package {
    pub name: String,
    pub dir: PathBuf,
    pub path_deps: Vec<PathBuf>,
}

pub struct Workspace {
    pub root: PathBuf,
    pub packages: Vec<Package>,
}

pub fn parse(metadata: &str, normalise: impl Fn(&Path) -> PathBuf) -> Result<Workspace, String> {
    let json: Value = serde_json::from_str(metadata).map_err(|e| format!("cargo metadata: {e}"))?;
    let root = json["workspace_root"]
        .as_str()
        .ok_or("cargo metadata has no workspace_root")?;
    let packages = json["packages"]
        .as_array()
        .ok_or("cargo metadata has no packages")?
        .iter()
        .filter_map(|p| {
            let manifest = Path::new(p["manifest_path"].as_str()?);
            Some(Package {
                name: p["name"].as_str()?.to_owned(),
                dir: normalise(manifest.parent()?),
                path_deps: p["dependencies"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|d| Some(normalise(Path::new(d["path"].as_str()?))))
                    .collect(),
            })
        })
        .collect();
    Ok(Workspace {
        root: normalise(Path::new(root)),
        packages,
    })
}

impl Workspace {
    /// The package whose directory most closely contains `file`.
    pub fn owner(&self, file: &Path) -> Option<&Package> {
        self.packages
            .iter()
            .filter(|p| file.starts_with(&p.dir))
            .max_by_key(|p| p.dir.components().count())
    }

    /// Every package that depends on `package`, directly or through others, in name order.
    pub fn dependents(&self, package: &Package) -> Vec<&Package> {
        let mut found: Vec<&Package> = Vec::new();
        let mut frontier = vec![package.dir.clone()];
        while let Some(dir) = frontier.pop() {
            for p in &self.packages {
                if p.path_deps.contains(&dir)
                    && p.name != package.name
                    && !found.iter().any(|f| f.name == p.name)
                {
                    found.push(p);
                    frontier.push(p.dir.clone());
                }
            }
        }
        found.sort_by(|a, b| a.name.cmp(&b.name));
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const METADATA: &str = r#"{"workspace_root":"/w","packages":[
        {"name":"widgets","manifest_path":"/w/widgets/Cargo.toml","dependencies":[{"name":"egui"}]},
        {"name":"app","manifest_path":"/w/app/Cargo.toml","dependencies":[{"name":"widgets","path":"/w/widgets"}]},
        {"name":"bench","manifest_path":"/w/app/bench/Cargo.toml","dependencies":[{"name":"app","path":"/w/app"}]},
        {"name":"other","manifest_path":"/w/other/Cargo.toml","dependencies":[]}
    ]}"#;

    #[test]
    fn finds_owner_and_transitive_dependents() {
        let ws = parse(METADATA, Path::to_path_buf).unwrap();
        assert_eq!(ws.root, PathBuf::from("/w"));
        let widgets = ws.owner(Path::new("/w/widgets/src/cards.rs")).unwrap();
        assert_eq!(widgets.name, "widgets");
        // The nested package wins over its parent directory's package.
        assert_eq!(
            ws.owner(Path::new("/w/app/bench/src/main.rs"))
                .unwrap()
                .name,
            "bench"
        );
        let names: Vec<_> = ws
            .dependents(widgets)
            .iter()
            .map(|p| p.name.as_str())
            .collect();
        assert_eq!(names, ["app", "bench"]);
        assert!(ws.owner(Path::new("/elsewhere/x.rs")).is_none());
    }
}
