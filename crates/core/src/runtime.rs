use crate::{
    EditSession, Operation, Request, Response, SessionInfo, Snapshot,
    frame::{Frame, FrameInfo, FrameMeta, unix_ms},
    frames::FrameStore,
    protocol::{read_manifest, read_message, write_response},
};
use serde_json::Value;
use std::{
    fs::OpenOptions,
    io::Write,
    net::{TcpListener, TcpStream},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

/// Whole-request read budget, and the write timeout, for one client on the worker.
const REQUEST_BUDGET: Duration = Duration::from_millis(250);

enum Command {
    Reload,
    Frame(Box<(Frame, FrameMeta, u128)>),
    Stop,
}

#[derive(Default)]
struct FrameStatus {
    latest: Option<FrameInfo>,
    error: Option<String>,
}

/// One worker owns file reloads and editing. The UI only reads snapshots.
pub struct Runtime {
    state: Arc<Mutex<Snapshot>>,
    observation: Arc<Mutex<Option<Value>>>,
    commands: mpsc::Sender<Command>,
    worker: Option<thread::JoinHandle<()>>,
    close_requested: Arc<AtomicBool>,
    capture_requested: Arc<AtomicBool>,
    frame: Arc<Mutex<FrameStatus>>,
    patches: Arc<AtomicU64>,
}

impl Runtime {
    pub fn start(
        mut session: EditSession,
        watch: bool,
        manifest: Option<PathBuf>,
        wake: impl Fn() + Send + 'static,
    ) -> Result<Self, String> {
        let endpoint = manifest.map(Endpoint::new).transpose()?;
        let mut frames = endpoint
            .as_ref()
            .map(|e| FrameStore::beside(&e.path))
            .transpose()?;
        let capture_requested = Arc::new(AtomicBool::new(false));
        let capture = Arc::clone(&capture_requested);
        let frame = Arc::new(Mutex::new(FrameStatus::default()));
        let latest_frame = Arc::clone(&frame);
        let state = Arc::new(Mutex::new(session.snapshot()));
        let observation = Arc::new(Mutex::new(None));
        let published = Arc::clone(&state);
        let observed = Arc::clone(&observation);
        let close_requested = Arc::new(AtomicBool::new(false));
        let closing = Arc::clone(&close_requested);
        let (commands, receiver) = mpsc::channel();
        let worker = thread::spawn(move || {
            let mut next_poll = Instant::now();
            loop {
                match receiver.recv_timeout(Duration::from_millis(10)) {
                    Ok(Command::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Ok(Command::Reload) => {
                        session.reload();
                        publish(&session, &published);
                        wake();
                    }
                    Ok(Command::Frame(pending)) => {
                        let (image, meta, captured) = *pending;
                        if let Some(store) = &mut frames {
                            let stored = store.store(&image, meta, captured);
                            let mut status = latest_frame.lock().expect("frame lock");
                            match stored {
                                Ok(info) => {
                                    status.latest = Some(info);
                                    status.error = None;
                                }
                                Err(error) => {
                                    status.error = Some(format!("Cannot store frame: {error}"));
                                }
                            }
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
                if watch && Instant::now() >= next_poll {
                    next_poll = Instant::now() + Duration::from_millis(100);
                    if session.poll() {
                        publish(&session, &published);
                        wake();
                    }
                }
                if let Some(endpoint) = &endpoint {
                    // Bound request work per tick so file watching cannot starve.
                    for _ in 0..8 {
                        let Ok((mut stream, _)) = endpoint.listener.accept() else {
                            break;
                        };
                        // Windows and BSD accepted sockets inherit the listener's non-blocking
                        // mode. Timeouts need a blocking stream; without this, a request whose
                        // bytes arrive just after the accept is silently dropped.
                        if stream.set_nonblocking(false).is_err() {
                            continue;
                        }
                        let _ = stream.set_write_timeout(Some(REQUEST_BUDGET));
                        let before = session.revision();
                        let reply = dispatch(
                            &mut stream,
                            &endpoint.info.token,
                            &mut session,
                            &observed,
                            &closing,
                            &capture,
                            &latest_frame,
                        );
                        let changed = session.revision() != before;
                        if changed {
                            publish(&session, &published);
                        }
                        // A client polling `inspect` must not make the host redraw each time.
                        if changed || reply.as_ref().is_ok_and(|(_, for_host)| *for_host) {
                            wake();
                        }
                        // Invalid/unauthenticated messages receive no application state.
                        if let Ok((response, _)) = reply {
                            let _ = write_response(&mut stream, response);
                        }
                    }
                }
            }
        });
        Ok(Self {
            state,
            observation,
            commands,
            worker: Some(worker),
            close_requested,
            capture_requested,
            frame,
            patches: Arc::new(AtomicU64::new(0)),
        })
    }

    pub fn snapshot(&self) -> Snapshot {
        self.state.lock().expect("snapshot lock").clone()
    }
    pub fn close_requested(&self) -> bool {
        self.close_requested.load(Ordering::Relaxed)
    }
    pub fn record_observation(&self, value: Value) {
        *self.observation.lock().expect("observation lock") = Some(value);
    }
    pub fn reload(&self) {
        let _ = self.commands.send(Command::Reload);
    }
    /// True once per client capture request. The host then captures its next drawn frame.
    pub fn take_capture_request(&self) -> bool {
        self.capture_requested.swap(false, Ordering::Relaxed)
    }
    /// Store a captured frame. Encoding runs on the worker, not the UI thread.
    /// Without a session manifest frames are discarded.
    pub fn record_frame(&self, frame: Frame, meta: FrameMeta) {
        let _ = self
            .commands
            .send(Command::Frame(Box::new((frame, meta, unix_ms()))));
    }
    /// Counter a code hot-patch handler increments. It lives in this crate, outside the patched
    /// binary crate, so patched and original code read the same value.
    pub fn patch_counter(&self) -> Arc<AtomicU64> {
        Arc::clone(&self.patches)
    }
    pub fn code_patches(&self) -> u64 {
        self.patches.load(Ordering::Relaxed)
    }
    pub fn latest_frame(&self) -> Option<FrameInfo> {
        self.frame.lock().expect("frame lock").latest.clone()
    }
}

fn publish(session: &EditSession, state: &Mutex<Snapshot>) {
    *state.lock().expect("snapshot lock") = session.snapshot();
}

/// The response, and whether the host must act on the request (draw a capture, or close).
fn dispatch(
    stream: &mut TcpStream,
    token: &str,
    session: &mut EditSession,
    observation: &Mutex<Option<Value>>,
    closing: &AtomicBool,
    capture: &AtomicBool,
    frame: &Mutex<FrameStatus>,
) -> Result<(Response, bool), String> {
    let request: Request = serde_json::from_slice(&read_message(stream, REQUEST_BUDGET)?)
        .map_err(|e| e.to_string())?;
    if request.token != token {
        return Err("Invalid session token".into());
    }
    let describe = matches!(request.operation, Operation::Describe);
    let for_host = matches!(request.operation, Operation::Capture | Operation::Close);
    let result = if !matches!(request.operation, Operation::Preview) && !request.changes.is_empty()
    {
        Err("changes are only valid for preview".to_owned())
    } else {
        match request.operation {
            Operation::Inspect | Operation::Describe => Ok(()),
            Operation::Capture => {
                capture.store(true, Ordering::Relaxed);
                Ok(())
            }
            Operation::Preview => request
                .expected_revision
                .ok_or_else(|| "expected_revision is required".to_owned())
                .and_then(|revision| session.preview(revision, request.changes)),
            Operation::Save => request
                .expected_revision
                .ok_or_else(|| "expected_revision is required".to_owned())
                .and_then(|revision| session.save(revision)),
            Operation::Undo => request
                .expected_revision
                .ok_or_else(|| "expected_revision is required".to_owned())
                .and_then(|revision| session.undo(revision)),
            Operation::Revert => request
                .expected_revision
                .ok_or_else(|| "expected_revision is required".to_owned())
                .and_then(|revision| session.revert(revision)),
            Operation::Close => request
                .expected_revision
                .ok_or_else(|| "expected_revision is required".to_owned())
                .and_then(|revision| session.ready_to_close(revision))
                .map(|()| closing.store(true, Ordering::Relaxed)),
        }
    };
    let ok = result.is_ok();
    let frame = frame.lock().expect("frame lock");
    let response = Response {
        ok,
        error: result.err(),
        state: session.snapshot(),
        schema: describe.then(|| session.schema().clone()),
        observation: observation.lock().expect("observation lock").clone(),
        frame: frame.latest.clone(),
        frame_error: frame.error.clone(),
    };
    Ok((response, ok && for_host))
}

struct Endpoint {
    listener: TcpListener,
    info: SessionInfo,
    path: PathBuf,
}

impl Endpoint {
    fn new(path: PathBuf) -> Result<Self, String> {
        let listener =
            TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).map_err(|e| e.to_string())?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let mut random = [0; 32];
        getrandom::fill(&mut random).map_err(|e| e.to_string())?;
        let info = SessionInfo {
            protocol_version: 1,
            address: listener.local_addr().map_err(|e| e.to_string())?,
            token: random.iter().map(|byte| format!("{byte:02x}")).collect(),
            pid: std::process::id(),
        };
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&path).map_err(|e| {
            format!("Cannot create session manifest (use a new path if one already exists): {e}")
        })?;
        file.write_all(&serde_json::to_vec(&info).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        Ok(Self {
            listener,
            info,
            path,
        })
    }
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        if read_manifest(&self.path).is_ok_and(|info| info.token == self.info.token) {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Stop);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
