//! Process identities and bounded cleanup of a runner-owned compiler tree.
use std::{
    collections::BTreeSet,
    process::Child,
    thread,
    time::{Duration, Instant},
};
use sysinfo::{Pid, Process, ProcessesToUpdate, System};

#[derive(Clone, Copy, Debug)]
pub struct Identity {
    pub pid: u32,
    start: u64,
}
impl Identity {
    pub fn get(pid: u32) -> Option<Self> {
        let mut system = System::new();
        system.refresh_processes(ProcessesToUpdate::Some(&[Pid::from_u32(pid)]), true);
        system.process(Pid::from_u32(pid)).map(|p| Self {
            pid,
            start: p.start_time(),
        })
    }
    pub fn alive(self) -> bool {
        Self::get(self.pid).is_some_and(|p| p.start == self.start)
    }
    /// `PID START` for a lock file. The start time tells a recycled PID from the owner.
    pub fn stamp(self) -> String {
        format!("{} {}\n", self.pid, self.start)
    }
}

/// Whether the process that wrote a lock stamp still runs. `None` if the text names no PID.
/// A stamp without a readable start time (older lock format) matches any live process
/// with that PID, which errs towards refusing a takeover.
pub fn stamp_owner_alive(stamp: &str) -> Option<bool> {
    let mut parts = stamp.split_whitespace();
    let pid = parts.next()?.parse().ok()?;
    let start = parts.next().and_then(|s| s.parse::<u64>().ok());
    Some(Identity::get(pid).is_some_and(|p| start.is_none_or(|s| s == p.start)))
}

pub enum App {
    Child(Child),
    Attached(Identity),
}
impl App {
    pub fn pid(&self) -> u32 {
        match self {
            Self::Child(c) => c.id(),
            Self::Attached(i) => i.pid,
        }
    }
    pub fn alive(&mut self) -> Result<bool, String> {
        match self {
            Self::Child(c) => c.try_wait().map(|s| s.is_none()).map_err(|e| e.to_string()),
            Self::Attached(i) => Ok(i.alive()),
        }
    }
    /// Whether an app that has ended reported success. `None` if its parent is dx, not the
    /// runner: only the parent gets the exit status.
    pub fn succeeded(&mut self) -> Option<bool> {
        match self {
            Self::Child(c) => c.try_wait().ok().flatten().map(|s| s.success()),
            Self::Attached(_) => None,
        }
    }
}

fn descendants(system: &System, root: Pid) -> BTreeSet<Pid> {
    let mut result = BTreeSet::from([root]);
    loop {
        let before = result.len();
        for (pid, p) in system.processes() {
            if p.parent().is_some_and(|p| result.contains(&p)) {
                result.insert(*pid);
            }
        }
        if before == result.len() {
            return result;
        }
    }
}

pub fn owns(child: &Child, pid: u32) -> bool {
    let mut system = System::new();
    system.refresh_processes(ProcessesToUpdate::All, true);
    descendants(&system, Pid::from_u32(child.id())).contains(&Pid::from_u32(pid))
}

/// The supervisor and everything it started, without the preserved app's own tree.
fn owned_tree(system: &System, child: &Child, preserve: Option<Identity>) -> BTreeSet<Pid> {
    let mut owned = descendants(system, Pid::from_u32(child.id()));
    if let Some(app) = preserve.filter(|p| p.alive()) {
        for pid in descendants(system, Pid::from_u32(app.pid)) {
            owned.remove(&pid);
        }
    }
    owned
}

/// The processes a supervisor has started, without itself and the preserved app.
/// Windows console hosts are left out: they do not compile, and the app may use one.
fn builds<'a>(
    system: &'a System,
    child: &Child,
    preserve: Option<Identity>,
) -> impl Iterator<Item = &'a Process> {
    let supervisor = child.id();
    owned_tree(system, child, preserve)
        .into_iter()
        .filter(move |pid| pid.as_u32() != supervisor)
        .filter_map(|pid| system.process(pid))
        .filter(|process| {
            !["conhost.exe", "OpenConsole.exe"]
                .iter()
                .any(|host| process.name().eq_ignore_ascii_case(host))
        })
}

/// Whether the supervisor has Cargo or rustc running. Its other processes do not count: one
/// may be an app that never opens its session, which must not look like a long build.
pub fn compiling(child: &Child) -> bool {
    let mut system = System::new();
    system.refresh_processes(ProcessesToUpdate::All, true);
    builds(&system, child, None).any(|process| {
        std::path::Path::new(process.name())
            .file_stem()
            .is_some_and(|name| name == "cargo" || name == "rustc")
    })
}

/// Stops the builds a supervisor has started, but neither the supervisor nor the preserved
/// app. Returns how many processes it found, so the caller can repeat until there are none.
pub fn stop_builds(child: &Child, preserve: Option<Identity>) -> usize {
    let mut system = System::new();
    system.refresh_processes(ProcessesToUpdate::All, true);
    builds(&system, child, preserve).map(Process::kill).count()
}

pub fn stop_compilers(child: &mut Child, preserve: Option<Identity>) -> Result<(), String> {
    let mut system = System::new();
    system.refresh_processes(ProcessesToUpdate::All, true);
    let owned = owned_tree(&system, child, preserve);
    let identities: Vec<_> = owned
        .iter()
        .filter_map(|pid| system.process(*pid).map(|p| (*pid, p.start_time())))
        .collect();
    // Stop the supervisor first, so it cannot start another build during cleanup.
    if child.try_wait().map_err(|e| e.to_string())?.is_none() {
        child.kill().map_err(|e| e.to_string())?;
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        system.refresh_processes(ProcessesToUpdate::All, true);
        let mut remaining = false;
        for (pid, start) in &identities {
            if let Some(p) = system.process(*pid).filter(|p| p.start_time() == *start) {
                remaining = true;
                p.kill();
            }
        }
        let _ = child.try_wait();
        if !remaining {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(
                "Owned patch compiler did not stop; refusing a competing Cargo build".into(),
            );
        }
        thread::sleep(Duration::from_millis(50));
    }
}

pub fn executable(identity: Identity) -> Option<std::path::PathBuf> {
    let mut system = System::new();
    system.refresh_processes(
        ProcessesToUpdate::Some(&[Pid::from_u32(identity.pid)]),
        true,
    );
    system
        .process(Pid::from_u32(identity.pid))
        .filter(|p| p.start_time() == identity.start)?
        .exe()
        .map(std::path::Path::to_path_buf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    /// A shell that runs one long command after another, like a supervisor and its compiler.
    fn supervisor() -> Child {
        let (shell, flag, script) = if cfg!(windows) {
            let ping = "ping -n 60 127.0.0.1";
            ("cmd", "/c", format!("{ping} & {ping}"))
        } else {
            ("sh", "-c", "sleep 60; sleep 60".to_owned())
        };
        Command::new(shell)
            .args([flag, &script])
            .stdout(Stdio::null())
            .spawn()
            .unwrap()
    }

    fn build_of(child: &Child) -> Identity {
        for _ in 0..200 {
            let mut system = System::new();
            system.refresh_processes(ProcessesToUpdate::All, true);
            let build = system.processes().iter().find(|(_, p)| {
                p.parent() == Some(Pid::from_u32(child.id()))
                    && !p.name().eq_ignore_ascii_case("conhost.exe")
            });
            if let Some(found) = build.and_then(|(pid, _)| Identity::get(pid.as_u32())) {
                return found;
            }
            thread::sleep(Duration::from_millis(25));
        }
        panic!("the supervisor started nothing");
    }

    #[test]
    fn stopping_builds_keeps_the_supervisor_and_the_app() {
        let mut child = supervisor();
        let first = build_of(&child);
        let compiling = compiling(&child);
        let kept = stop_builds(&child, Some(first));
        let app_alive = first.alive();
        let stopped = stop_builds(&child, None);
        let second = build_of(&child);
        let supervisor_alive = child.try_wait().unwrap().is_none();
        stop_compilers(&mut child, None).unwrap();
        assert!(
            !compiling,
            "an app that is not a compiler looked like a build"
        );
        assert_eq!(kept, 0);
        assert!(app_alive);
        assert_eq!(stopped, 1);
        assert!(!first.alive());
        assert!(supervisor_alive);
        assert!(!second.alive());
    }
}
