use crate::{Schema, Snapshot};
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
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SessionInfo {
    pub protocol_version: u32,
    pub address: SocketAddr,
    pub token: String,
    pub pid: u32,
}

pub fn call(
    path: &Path,
    operation: Operation,
    expected_revision: Option<u64>,
    changes: BTreeMap<String, Value>,
) -> Result<Response, String> {
    let info: SessionInfo =
        serde_json::from_slice(&crate::file::read_bounded(path)?).map_err(|e| e.to_string())?;
    if info.protocol_version != 1 || !info.address.ip().is_loopback() {
        return Err("Unsupported or non-local session manifest".into());
    }
    let mut stream = TcpStream::connect_timeout(&info.address, Duration::from_secs(2))
        .map_err(|e| format!("Cannot connect to local session: {e}"))?;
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
    let mut bytes = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    bytes.push(b'\n');
    if bytes.len() as u64 > MESSAGE_LIMIT {
        return Err("Message exceeds the protocol size limit".into());
    }
    stream.write_all(&bytes).map_err(|e| e.to_string())
}
