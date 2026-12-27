//! Process identities and bounded cleanup of a runner-owned compiler tree.
use std::{
    collections::{BTreeMap, BTreeSet},
    process::Child,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use sysinfo::{Pid, Process, ProcessesToUpdate, System};

/// Seconds by which a process start and a file time may disagree: starts are whole seconds,
/// Linux derives them from a rounded boot time, and FAT stores file times in steps of two.
const CLOCK_MARGIN: u64 = 5;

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
    /// Whether this process certainly started after `time`, so that it cannot have written a
    /// file last changed then. `false` when either time is unknown (recorded as zero).
    pub fn started_after(self, time: SystemTime) -> bool {
        time.duration_since(UNIX_EPOCH)
            .is_ok_and(|t| !t.is_zero() && self.start > t.as_secs().saturating_add(CLOCK_MARGIN))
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

/// `root` and everything it started, from `(PID, parent PID, start time)` rows.
///
/// A parent PID alone proves nothing on Windows: a process keeps the PID of a dead parent, and
/// Windows gives that PID to a new process. A real child cannot have started before its parent,
/// so an older one is a stranger, and so is everything reached only through it. Times are whole
/// seconds, so an equal start counts as a child.
///
/// An unknown start is zero (no permission to open the process). Such a process is not owned,
/// nor is anything below it: the caller kills what is returned, and a compiler left running
/// does less harm than a stopped stranger. For the root only, `earliest` replaces an unknown
/// start; with neither, the root stands alone.
fn tree(processes: &[(Pid, Option<Pid>, u64)], root: Pid, earliest: u64) -> BTreeSet<Pid> {
    let root_start = processes
        .iter()
        .find(|(pid, _, start)| *pid == root && *start != 0)
        .map_or(earliest, |(_, _, start)| *start);
    let mut owned = BTreeMap::from([(root, root_start)]);
    loop {
        let before = owned.len();
        for (pid, parent, start) in processes {
            let started_by_owned = parent
                .and_then(|parent| owned.get(&parent))
                .is_some_and(|parent_start| *parent_start != 0 && parent_start <= start);
            if started_by_owned {
                owned.entry(*pid).or_insert(*start);
            }
        }
        if before == owned.len() {
            return owned.into_keys().collect();
        }
    }
}

fn descendants(system: &System, root: Pid, earliest: u64) -> BTreeSet<Pid> {
    let processes: Vec<_> = system
        .processes()
        .iter()
        .map(|(pid, p)| (*pid, p.parent(), p.start_time()))
        .collect();
    tree(&processes, root, earliest)
}

/// The supervisor and everything it started. A supervisor that has exited is no longer listed,
/// but its compilers may still run and must be found. It cannot have started before this
/// runner, and its open handle keeps Windows from reusing its PID in the meantime.
fn supervised(system: &System, child: &Child) -> BTreeSet<Pid> {
    let runner_start = system
        .process(Pid::from_u32(std::process::id()))
        .map_or(0, Process::start_time);
    descendants(system, Pid::from_u32(child.id()), runner_start)
}

pub fn owns(child: &Child, pid: u32) -> bool {
    let mut system = System::new();
    system.refresh_processes(ProcessesToUpdate::All, true);
    supervised(&system, child).contains(&Pid::from_u32(pid))
}

/// The supervisor and everything it started, without the preserved app's own tree.
fn owned_tree(system: &System, child: &Child, preserve: Option<Identity>) -> BTreeSet<Pid> {
    let mut owned = supervised(system, child);
    if let Some(app) = preserve.filter(|p| p.alive()) {
        for pid in descendants(system, Pid::from_u32(app.pid), app.start) {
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

    fn pids<const N: usize>(pids: [u32; N]) -> BTreeSet<Pid> {
        pids.map(Pid::from_u32).into()
    }

    fn row(pid: u32, parent: u32, start: u64) -> (Pid, Option<Pid>, u64) {
        (Pid::from_u32(pid), Some(Pid::from_u32(parent)), start)
    }

    #[test]
    fn a_process_older_than_the_parent_it_names_is_a_stranger_with_all_its_children() {
        let supervisor = Pid::from_u32(10);
        let processes = [
            // Children first, so the result cannot depend on the order of the table.
            row(12, 11, 105),
            row(11, 10, 100),
            row(10, 1, 100),
            // PID 10 belonged to the dead parent of 20 before the supervisor got it.
            row(21, 20, 120),
            row(20, 10, 50),
            // The same, further down: 12 is a compiler with a recycled PID.
            row(23, 22, 130),
            row(22, 12, 104),
            // The start time could not be read.
            row(31, 30, 130),
            row(30, 11, 0),
        ];
        assert_eq!(tree(&processes, supervisor, 1), pids([10, 11, 12]));
    }

    #[test]
    fn a_supervisor_with_an_unknown_start_owns_only_what_is_newer_than_the_runner() {
        let supervisor = Pid::from_u32(10);
        let gone = [row(12, 11, 105), row(11, 10, 100), row(20, 10, 50)];
        assert_eq!(tree(&gone, supervisor, 90), pids([10, 11, 12]));
        assert_eq!(tree(&gone, supervisor, 0), pids([10]));
        let unreadable = [row(10, 1, 0), row(11, 10, 100), row(20, 10, 50)];
        assert_eq!(tree(&unreadable, supervisor, 90), pids([10, 11]));
        assert_eq!(tree(&unreadable, supervisor, 0), pids([10]));
    }

    #[test]
    fn a_process_started_after_a_time_only_when_both_are_known_and_clearly_apart() {
        let time = UNIX_EPOCH + Duration::from_secs(1000);
        let started = |start| Identity { pid: 1, start }.started_after(time);
        assert!(started(1001 + CLOCK_MARGIN));
        assert!(!started(1000 + CLOCK_MARGIN) && !started(900) && !started(0));
        let process = Identity {
            pid: 1,
            start: 1000,
        };
        assert!(!process.started_after(UNIX_EPOCH));
        assert!(!process.started_after(UNIX_EPOCH - Duration::from_secs(1)));
    }

    /// Unix gives orphans a new parent, so only Windows can still find them.
    #[cfg(windows)]
    #[test]
    fn a_build_whose_supervisor_has_exited_is_still_stopped() {
        let mut child = supervisor();
        let build = build_of(&child);
        child.kill().unwrap();
        child.wait().unwrap();
        let survived = build.alive();
        stop_compilers(&mut child, None).unwrap();
        assert!(survived);
        assert!(!build.alive());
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
