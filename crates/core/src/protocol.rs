use crate::{Schema, Snapshot, schema::excerpt};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    path::Path,
    time::{Duration, Instant},
};

pub(crate) const MESSAGE_LIMIT: u64 = 256 * 1024;

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    Inspect,
    Describe,
    Preview,
    Save,
    Undo,
    Revert,
    Close,
    /// Ask the host to capture its next drawn frame; poll `frame.seq` for the result.
    Capture,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub token: String,
    pub operation: Operation,
    pub expected_revision: Option<u64>,
    #[serde(default)]
    pub changes: BTreeMap<String, Value>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Response {
    pub ok: bool,
    pub error: Option<String>,
    pub state: Snapshot,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schema: Option<Schema>,
    pub observation: Option<Value>,
    /// Latest stored frame. Absent from hosts that do not capture frames.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<crate::FrameInfo>,
    /// Why the latest captured frame could not be stored. Cleared by the next stored frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_error: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SessionInfo {
    pub protocol_version: u32,
    pub address: SocketAddr,
    pub token: String,
    pub pid: u32,
}

pub(crate) fn read_manifest(path: &Path) -> Result<SessionInfo, String> {
    let shown = path.display();
    let bytes = crate::file::read_limited(path)
        .map_err(|error| {
            format!("Cannot read session manifest {shown}: {error}. The app may not be running")
        })?
        .ok_or_else(|| format!("Session manifest {shown} exceeds the 128 KiB limit"))?;
    serde_json::from_slice(&bytes)
        .map_err(|error| format!("{shown} is not a valid session manifest: {error}"))
}

pub fn call(
    path: &Path,
    operation: Operation,
    expected_revision: Option<u64>,
    changes: BTreeMap<String, Value>,
) -> Result<Response, String> {
    let info = read_manifest(path)?;
    if info.protocol_version != 1 || !info.address.ip().is_loopback() {
        return Err(format!(
            "Unsupported or non-local session manifest {}",
            path.display()
        ));
    }
    let mut stream = TcpStream::connect_timeout(&info.address, Duration::from_secs(2))
        .map_err(|e| {
            format!(
                "Cannot connect to local session: {e}. The app that wrote session manifest {} may not be running",
                path.display()
            )
        })?;
    stream
        .set_write_timeout(Some(Duration::from_secs(2)))
        .map_err(|e| e.to_string())?;
    write_message(
        &mut stream,
        &Request {
            token: info.token,
            operation,
            expected_revision,
            changes,
        },
    )?;
    serde_json::from_slice(&read_message(&mut stream, Duration::from_secs(2))?)
        .map_err(|e| e.to_string())
}

/// Reads one newline-terminated message within `budget`.
///
/// The budget covers the whole message, not each read, so a slow or silent peer cannot hold
/// the single runtime worker. The stream must be blocking: a non-blocking socket ignores
/// read timeouts and would drop any request whose bytes have not all arrived yet.
pub(crate) fn read_message(stream: &mut TcpStream, budget: Duration) -> Result<Vec<u8>, String> {
    let deadline = Instant::now() + budget;
    let mut bytes = vec![];
    let mut chunk = [0; 8192];
    while bytes.len() as u64 <= MESSAGE_LIMIT {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err("Message did not arrive in time".into());
        }
        stream
            .set_read_timeout(Some(remaining))
            .map_err(|e| e.to_string())?;
        let read = match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error.to_string()),
        };
        if let Some(end) = chunk[..read].iter().position(|byte| *byte == b'\n') {
            bytes.extend_from_slice(&chunk[..=end]);
            if bytes.len() as u64 > MESSAGE_LIMIT {
                break;
            }
            return Ok(bytes);
        }
        bytes.extend_from_slice(&chunk[..read]);
    }
    Err("Message is too large or missing its newline".into())
}

pub(crate) fn write_message(stream: &mut TcpStream, value: &impl Serialize) -> Result<(), String> {
    stream.write_all(&encode(value)?).map_err(|e| e.to_string())
}

/// Sends a trimmed response when the full one is over the limit. A client that receives nothing
/// cannot tell whether its request took effect.
pub(crate) fn write_response(stream: &mut TcpStream, response: Response) -> Result<(), String> {
    let bytes = match encode(&response) {
        Ok(bytes) => bytes,
        Err(_) => encode_trimmed(response)?,
    };
    stream.write_all(&bytes).map_err(|e| e.to_string())
}

fn encode(value: &impl Serialize) -> Result<Vec<u8>, String> {
    let mut bytes = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    bytes.push(b'\n');
    if bytes.len() as u64 > MESSAGE_LIMIT {
        return Err("Message exceeds the protocol size limit".into());
    }
    Ok(bytes)
}

fn encode_trimmed(mut response: Response) -> Result<Vec<u8>, String> {
    let shorten = |error: String| excerpt(&error, 400);
    // The request has already run, so say how it went as well as what is missing.
    let outcome = response
        .error
        .take()
        .map_or_else(|| "The request completed".to_owned(), shorten);
    let explain = |missing: &str| {
        Some(format!(
            "{outcome}. The response was too large to send, so {missing} were left out"
        ))
    };
    response.ok = false;
    response.error = explain("observation, schema and frame");
    response.schema = None;
    response.observation = None;
    response.frame = None;
    response.frame_error = response.frame_error.take().map(shorten);
    response.state.error = response.state.error.take().map(shorten);
    encode(&response).or_else(|_| {
        // Reached by a bundled baseline that is larger than any settings file may be.
        response.state.document.values.clear();
        response.error = explain("observation, schema, frame and state values");
        encode(&response)
    })
}
