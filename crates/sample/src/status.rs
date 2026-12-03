use std::{
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
    thread,
};

/// Optional local status output, written away from the UI thread.
pub struct StatusWriter {
    sender: Option<mpsc::SyncSender<String>>,
    last_queued: Mutex<String>,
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
                let write_once = || -> std::io::Result<()> {
                    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
                        std::fs::create_dir_all(parent)?;
                    }
                    // The status is replaceable telemetry, never the user's settings file.
                    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
                    std::fs::write(&temporary, &text)?;
                    std::fs::rename(&temporary, &path)?;
                    Ok(())
                };
                // Windows readers may briefly deny replacement while a file is open.
                let mut result = write_once();
                for _ in 0..5 {
                    if result.is_ok() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(10));
                    result = write_once();
                }
                *published_error.lock().expect("status error lock") = result
                    .err()
                    .map(|error| format!("Cannot write status: {error}"));
            }
        });
        Self {
            sender: Some(sender),
            last_queued: Mutex::new(String::new()),
            error,
            worker: Some(worker),
        }
    }

    pub fn submit(&self, report: serde_json::Value) -> bool {
        let text = serde_json::to_string_pretty(&report).expect("status is serialisable");
        let mut last = self.last_queued.lock().expect("status queue lock");
        if text == *last {
            return true;
        }
        match self
            .sender
            .as_ref()
            .expect("active status sender")
            .try_send(text.clone())
        {
            Ok(()) => {
                *last = text;
                true
            }
            Err(mpsc::TrySendError::Full(_)) => false,
            Err(mpsc::TrySendError::Disconnected(_)) => false,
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
