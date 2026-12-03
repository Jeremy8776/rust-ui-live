use eframe::egui;
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
    thread,
    time::Duration,
};

/// Optional local status output, written away from the UI thread.
pub struct StatusWriter {
    sender: Option<mpsc::SyncSender<String>>,
    last_queued: String,
    error: Arc<Mutex<Option<String>>>,
    worker: Option<thread::JoinHandle<()>>,
}

impl StatusWriter {
    pub fn new(path: PathBuf) -> Self {
        let (sender, receiver) = mpsc::sync_channel::<String>(1);
        let error = Arc::new(Mutex::new(None));
        let published_error = Arc::clone(&error);
        let worker = thread::spawn(move || {
            for text in receiver {
                let result = (|| -> std::io::Result<()> {
                    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
                        std::fs::create_dir_all(parent)?;
                    }
                    // The status is replaceable telemetry, never the user's settings file.
                    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
                    std::fs::write(&temporary, text)?;
                    std::fs::rename(&temporary, &path)?;
                    Ok(())
                })();
                *published_error.lock().expect("status error lock") = result
                    .err()
                    .map(|error| format!("Cannot write status: {error}"));
            }
        });
        Self {
            sender: Some(sender),
            last_queued: String::new(),
            error,
            worker: Some(worker),
        }
    }

    pub fn submit(&mut self, report: serde_json::Value, ctx: &egui::Context) {
        let text = serde_json::to_string_pretty(&report).expect("status is serialisable");
        if text == self.last_queued {
            return;
        }
        match self
            .sender
            .as_ref()
            .expect("active status sender")
            .try_send(text.clone())
        {
            Ok(()) => self.last_queued = text,
            Err(mpsc::TrySendError::Full(_)) => {
                ctx.request_repaint_after(Duration::from_millis(20))
            }
            Err(mpsc::TrySendError::Disconnected(_)) => {}
        }
    }

    pub fn error(&self) -> Option<String> {
        self.error.lock().expect("status error lock").clone()
    }
}

impl Drop for StatusWriter {
    fn drop(&mut self) {
        self.sender.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
