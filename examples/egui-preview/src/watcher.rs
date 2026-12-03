use eframe::egui;
use rust_ui_live_core::{LiveFile, Snapshot};
use std::{
    sync::{Arc, Mutex, mpsc},
    thread,
    time::Duration,
};

enum Command {
    Reload,
    Stop,
}

pub struct Watcher {
    state: Arc<Mutex<Snapshot>>,
    commands: mpsc::Sender<Command>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Watcher {
    pub fn new(mut file: LiveFile, ctx: egui::Context, watch: bool) -> Self {
        file.poll();
        let state = Arc::new(Mutex::new(file.snapshot().clone()));
        let published = Arc::clone(&state);
        let (commands, receiver) = mpsc::channel();
        let worker = thread::spawn(move || {
            loop {
                match receiver.recv_timeout(Duration::from_millis(100)) {
                    Ok(Command::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Ok(Command::Reload) => file.request_reload(),
                    Err(mpsc::RecvTimeoutError::Timeout) if !watch => continue,
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
                if file.poll() {
                    let snapshot = file.snapshot().clone();
                    eprintln!(
                        "live settings: revision {} ({})",
                        snapshot.revision,
                        snapshot.error.as_deref().unwrap_or("accepted")
                    );
                    *published.lock().expect("snapshot lock") = snapshot;
                    ctx.request_repaint();
                }
            }
        });
        Self {
            state,
            commands,
            worker: Some(worker),
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        self.state.lock().expect("snapshot lock").clone()
    }

    pub fn reload(&self) {
        let _ = self.commands.send(Command::Reload);
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Stop);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
