//! Process identities and bounded cleanup of a runner-owned compiler tree.
use std::{
    collections::BTreeSet,
    process::Child,
    thread,
    time::{Duration, Instant},
};
use sysinfo::{Pid, ProcessesToUpdate, System};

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

pub fn stop_compilers(child: &mut Child, preserve: Option<Identity>) -> Result<(), String> {
    let mut system = System::new();
    system.refresh_processes(ProcessesToUpdate::All, true);
    let mut owned = descendants(&system, Pid::from_u32(child.id()));
    if let Some(app) = preserve.filter(|p| p.alive()) {
        for pid in descendants(&system, Pid::from_u32(app.pid)) {
            owned.remove(&pid);
        }
    }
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
