//! mpv JSON IPC transport (`--input-ipc-server`).
//! Unix: socket. Windows: named pipe opened as a file, with a reader thread
//! because `File` has no `set_read_timeout`.
//! No mpv types escape; maps to [`PlayerEvent`]. **No shell.** Timeouts on
//! read/write; `request_id` correlation; async events buffered. Pure helpers
//! (`command_json`, `parse_event`, `parse_response`) are unit-tested.

use std::io::{Read, Write};
use std::time::{Duration, Instant};

#[cfg(unix)]
use std::os::unix::net::UnixStream;

#[cfg(windows)]
use std::fs::File;
#[cfg(windows)]
use std::sync::mpsc::{self, Receiver, Sender};

use serde_json::Value;

use crate::core::player::{PlayerError, PlayerEvent, Volume};

/// Build a mpv `command` JSON string with `request_id`. `args` are argv-style.
pub fn command_json(args: &[Value], request_id: u64) -> String {
    let mut v = serde_json::Map::new();
    v.insert("command".into(), Value::Array(args.to_vec()));
    v.insert("request_id".into(), Value::from(request_id));
    Value::Object(v).to_string()
}

pub fn str_arg(s: &str) -> Value {
    Value::String(s.to_string())
}
pub fn num_arg(n: f64) -> Value {
    Value::from(n)
}
pub fn bool_arg(b: bool) -> Value {
    Value::Bool(b)
}

/// Parse a mpv async event line → [`PlayerEvent`]. `None` if not an event or
/// not interesting. (Responses with `request_id` are not events.)
pub fn parse_event(line: &str) -> Option<PlayerEvent> {
    let v: Value = serde_json::from_str(line).ok()?;
    let event = v.get("event")?.as_str()?;

    match event {
        "file-loaded" | "playback-restart" => Some(PlayerEvent::Started),
        "seek" => Some(PlayerEvent::Seeked(Duration::ZERO)),
        "end-file" => {
            let reason = v.get("reason").and_then(Value::as_str).unwrap_or("");
            match reason {
                "eof" => Some(PlayerEvent::TrackEnded),
                "error" => Some(PlayerEvent::Error(PlayerError::LoadFailed(
                    v.get("file_error")
                        .and_then(Value::as_str)
                        .unwrap_or("end-file error")
                        .to_string(),
                ))),
                "stop" => Some(PlayerEvent::Stopped),
                "quit" => Some(PlayerEvent::ProcessTerminated),
                "redirect" => None,
                _ => Some(PlayerEvent::Stopped),
            }
        }
        "shutdown" => Some(PlayerEvent::ProcessTerminated),
        "property-change" => parse_property_change(&v),
        _ => None, // "log-message", "idle-active", etc.
    }
}

fn parse_icy_title(v: &Value) -> Option<PlayerEvent> {
    let data = v.get("data")?;
    let title = data
        .get("icy-title")
        .or_else(|| data.get("icy-name"))
        .or_else(|| data.get("title"))
        .and_then(Value::as_str)?;
    if title.is_empty() {
        None
    } else {
        Some(PlayerEvent::StreamTitle(title.to_string()))
    }
}

fn parse_property_change(v: &Value) -> Option<PlayerEvent> {
    let name = v.get("name")?.as_str()?;
    let data = v.get("data");
    match name {
        "time-pos" => data
            .and_then(Value::as_f64)
            .filter(|x| x.is_finite() && *x >= 0.0)
            .map(|s| PlayerEvent::PositionChanged(Duration::from_secs_f64(s))),
        "duration" => data
            .and_then(Value::as_f64)
            .filter(|x| x.is_finite() && *x >= 0.0)
            .map(|s| PlayerEvent::DurationKnown(Duration::from_secs_f64(s))),
        "pause" => match data.and_then(Value::as_bool) {
            Some(true) => Some(PlayerEvent::Paused),
            Some(false) => Some(PlayerEvent::Resumed),
            None => None,
        },
        "volume" => data
            .and_then(Value::as_f64)
            .map(|v| PlayerEvent::VolumeChanged(Volume::new(v.clamp(0.0, 100.0) as u8))),
        "paused-for-cache" => data.and_then(Value::as_bool).map(PlayerEvent::Buffering),
        // Idle means nothing is playing. It is not a cache stall.
        "core-idle" => None,
        "metadata" => parse_icy_title(v), // M6 radio ICY
        _ => None,
    }
}

/// One IPC line is either an async event or a command response, never both.
enum Classified {
    Event(PlayerEvent),
    Response(u64, Result<Value, PlayerError>),
    Skip,
}

fn classify_line(line: &str) -> Classified {
    let Ok(v) = serde_json::from_str::<Value>(line) else {
        return Classified::Skip;
    };
    // Responses carry `request_id` and no `event`. Events carry `event`.
    // A line is routed once so a reply cannot be reordered as an event.
    if v.get("event").is_some() {
        return match parse_event(line) {
            Some(ev) => Classified::Event(ev),
            None => Classified::Skip,
        };
    }
    let Some(id) = v.get("request_id").and_then(Value::as_u64) else {
        return Classified::Skip;
    };
    match parse_response(line, id) {
        Some(result) => Classified::Response(id, result),
        None => Classified::Skip,
    }
}

/// Parse a mpv response; returns `Some(value)` if it matches `request_id`.
pub fn parse_response(line: &str, request_id: u64) -> Option<Result<Value, PlayerError>> {
    let v: Value = serde_json::from_str(line).ok()?;
    // events aren't responses
    if v.get("event").is_some() {
        return None;
    }
    let rid = v.get("request_id")?.as_u64()?;
    if rid != request_id {
        return None;
    }
    let error = v.get("error").and_then(Value::as_str).unwrap_or("");
    if error.is_empty() || error == "success" {
        Some(Ok(v))
    } else {
        Some(Err(PlayerError::Ipc(error.to_string())))
    }
}

enum SocketRead {
    Idle,
    Eof,
    Failed(PlayerError),
}

fn is_retryable(kind: std::io::ErrorKind) -> bool {
    matches!(
        kind,
        std::io::ErrorKind::WouldBlock
            | std::io::ErrorKind::TimedOut
            | std::io::ErrorKind::Interrupted
    )
}

/// Duplex IPC. Unix is non-blocking. Windows reads arrive from a thread so
/// the player thread never blocks in `Read` on a named pipe.
enum IpcStream {
    #[cfg(unix)]
    Unix(UnixStream),
    #[cfg(windows)]
    Win {
        write: File,
        incoming: Receiver<std::io::Result<Vec<u8>>>,
        buffered: Vec<u8>,
        eof: bool,
    },
}

#[cfg(unix)]
fn connect_stream(path: &str) -> std::io::Result<IpcStream> {
    let stream = UnixStream::connect(path)?;
    // Non-blocking so every read/write returns instead of stalling the
    // player thread. Timeouts below are the fallback if the flag fails.
    if stream.set_nonblocking(true).is_err() {
        stream.set_read_timeout(Some(Duration::from_millis(50)))?;
        stream.set_write_timeout(Some(Duration::from_millis(50)))?;
    }
    Ok(IpcStream::Unix(stream))
}

#[cfg(windows)]
fn connect_stream(path: &str) -> std::io::Result<IpcStream> {
    let write = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)?;
    let read = write.try_clone()?;
    let (tx, incoming) = mpsc::channel();
    std::thread::Builder::new()
        .name("termplay-mpv-ipc".into())
        .spawn(move || win_read_loop(read, tx))
        .map_err(|e| std::io::Error::other(e))?;
    Ok(IpcStream::Win {
        write,
        incoming,
        buffered: Vec::new(),
        eof: false,
    })
}

#[cfg(windows)]
fn win_read_loop(mut read: File, tx: Sender<std::io::Result<Vec<u8>>>) {
    let mut tmp = [0u8; 4096];
    loop {
        match read.read(&mut tmp) {
            Ok(0) => {
                let _ = tx.send(Ok(Vec::new()));
                break;
            }
            Ok(n) => {
                if tx.send(Ok(tmp[..n].to_vec())).is_err() {
                    break;
                }
            }
            Err(e) => {
                let _ = tx.send(Err(e));
                break;
            }
        }
    }
}

impl IpcStream {
    fn write_some(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        match self {
            #[cfg(unix)]
            IpcStream::Unix(stream) => stream.write(bytes),
            #[cfg(windows)]
            IpcStream::Win { write, .. } => write.write(bytes),
        }
    }

    fn flush_some(&mut self) -> std::io::Result<()> {
        match self {
            #[cfg(unix)]
            IpcStream::Unix(stream) => stream.flush(),
            #[cfg(windows)]
            IpcStream::Win { write, .. } => write.flush(),
        }
    }

    /// `Ok(None)` means no bytes are ready yet (not EOF).
    fn read_some(&mut self, tmp: &mut [u8]) -> std::io::Result<Option<usize>> {
        match self {
            #[cfg(unix)]
            IpcStream::Unix(stream) => match stream.read(tmp) {
                Ok(0) => Ok(Some(0)),
                Ok(n) => Ok(Some(n)),
                Err(e) if is_retryable(e.kind()) => Ok(None),
                Err(e) => Err(e),
            },
            #[cfg(windows)]
            IpcStream::Win {
                incoming,
                buffered,
                eof,
                ..
            } => {
                while let Ok(chunk) = incoming.try_recv() {
                    let chunk = chunk?;
                    if chunk.is_empty() {
                        *eof = true;
                        break;
                    }
                    buffered.extend_from_slice(&chunk);
                }
                if !buffered.is_empty() {
                    let n = tmp.len().min(buffered.len());
                    tmp[..n].copy_from_slice(&buffered[..n]);
                    buffered.drain(..n);
                    return Ok(Some(n));
                }
                if *eof {
                    return Ok(Some(0));
                }
                Ok(None)
            }
        }
    }
}

/// IPC client. Deadlines live in this type, not in a blocking `read`/`write`.
pub struct MpvIpc {
    stream: IpcStream,
    read_buf: Vec<u8>,
    pending_events: Vec<PlayerEvent>,
    next_request_id: u64,
    timeout: Duration,
}

impl MpvIpc {
    pub fn connect(path: &str, timeout: Duration) -> Result<Self, PlayerError> {
        let stream = connect_stream(path).map_err(|e| PlayerError::Ipc(e.to_string()))?;
        Ok(Self {
            stream,
            read_buf: Vec::with_capacity(4096),
            pending_events: Vec::new(),
            next_request_id: 0,
            timeout,
        })
    }

    /// Send a command; wait (with `self.timeout`) for matching `request_id`.
    /// Async events are buffered and are not parsed as replies.
    pub fn send_command(&mut self, args: &[Value]) -> Result<Value, PlayerError> {
        let id = self.next_request_id;
        self.next_request_id = self.next_request_id.wrapping_add(1);

        let mut line = command_json(args, id);
        line.push('\n');
        self.write_all_deadline(line.as_bytes())?;

        let deadline = Instant::now() + self.timeout;
        loop {
            match self.read_available() {
                SocketRead::Failed(e) => return Err(e),
                SocketRead::Eof => {
                    return Err(PlayerError::Ipc("mpv socket closed".into()));
                }
                SocketRead::Idle => {}
            }
            let mut response: Option<Result<Value, PlayerError>> = None;
            for raw in self.take_lines() {
                match classify_line(&raw) {
                    Classified::Event(ev) => self.pending_events.push(ev),
                    Classified::Response(rid, result) if rid == id => response = Some(result),
                    Classified::Response(_, _) | Classified::Skip => {}
                }
            }
            if let Some(resp) = response {
                return resp;
            }
            if Instant::now() >= deadline {
                return Err(PlayerError::Timeout);
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Fire-and-forget command (no response wait). For high-frequency props.
    pub fn send_command_no_wait(&mut self, args: &[Value]) -> Result<(), PlayerError> {
        let id = self.next_request_id;
        self.next_request_id = self.next_request_id.wrapping_add(1);
        let mut line = command_json(args, id);
        line.push('\n');
        self.write_all_deadline(line.as_bytes())
    }

    /// Read any available complete lines; buffer partials. Events only.
    pub fn poll_events(&mut self) -> Vec<PlayerEvent> {
        let _ = self.read_available();
        for raw in self.take_lines() {
            if let Classified::Event(ev) = classify_line(&raw) {
                self.pending_events.push(ev);
            }
        }
        std::mem::take(&mut self.pending_events)
    }

    fn write_all_deadline(&mut self, bytes: &[u8]) -> Result<(), PlayerError> {
        let deadline = Instant::now() + self.timeout;
        let mut off = 0;
        while off < bytes.len() {
            match self.stream.write_some(&bytes[off..]) {
                Ok(0) => return Err(PlayerError::Ipc("mpv socket closed".into())),
                Ok(n) => off += n,
                Err(e) if is_retryable(e.kind()) => {
                    if Instant::now() >= deadline {
                        return Err(PlayerError::Timeout);
                    }
                    std::thread::sleep(Duration::from_millis(1));
                }
                Err(e) => return Err(PlayerError::Ipc(e.to_string())),
            }
        }
        loop {
            match self.stream.flush_some() {
                Ok(()) => return Ok(()),
                Err(e) if is_retryable(e.kind()) => {
                    if Instant::now() >= deadline {
                        return Err(PlayerError::Timeout);
                    }
                    std::thread::sleep(Duration::from_millis(1));
                }
                Err(e) => return Err(PlayerError::Ipc(e.to_string())),
            }
        }
    }

    fn read_available(&mut self) -> SocketRead {
        let mut tmp = [0u8; 4096];
        loop {
            match self.stream.read_some(&mut tmp) {
                Ok(None) => return SocketRead::Idle,
                Ok(Some(0)) => return SocketRead::Eof,
                Ok(Some(n)) => self.read_buf.extend_from_slice(&tmp[..n]),
                Err(e) => return SocketRead::Failed(PlayerError::Ipc(e.to_string())),
            }
        }
    }

    fn take_lines(&mut self) -> Vec<String> {
        let mut lines = Vec::new();
        while let Some(pos) = self.read_buf.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = self.read_buf.drain(..=pos).collect();
            if let Ok(s) = std::str::from_utf8(&line) {
                let s = s.trim_end_matches(['\n', '\r']);
                if !s.is_empty() {
                    lines.push(s.to_string());
                }
            }
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::{Classified, classify_line};

    #[test]
    fn command_json_shape() {
        let s = command_json(
            &[str_arg("set_property"), str_arg("pause"), bool_arg(true)],
            7,
        );
        let v: Value = serde_json::from_str(&s).unwrap();
        assert_eq!(v["request_id"], 7);
        assert_eq!(v["command"][0], "set_property");
        assert_eq!(v["command"][2], true);
    }

    #[test]
    fn parse_response_matches_request_id() {
        let ok = r#"{"error":"success","request_id":3}"#;
        assert!(matches!(parse_response(ok, 3), Some(Ok(_))));
        assert!(parse_response(ok, 4).is_none());
        // events are not responses
        assert!(parse_response(r#"{"event":"idle-active","event-id":1}"#, 0).is_none());
        // mpv error
        let err = r#"{"error":"some error","request_id":3}"#;
        assert!(matches!(parse_response(err, 3), Some(Err(_))));
    }

    #[test]
    fn parse_end_file() {
        assert_eq!(
            parse_event(r#"{"event":"end-file","reason":"eof"}"#),
            Some(PlayerEvent::TrackEnded)
        );
        assert!(matches!(
            parse_event(r#"{"event":"end-file","reason":"error","file_error":"x"}"#),
            Some(PlayerEvent::Error(_))
        ));
        assert_eq!(
            parse_event(r#"{"event":"end-file","reason":"stop"}"#),
            Some(PlayerEvent::Stopped)
        );
        assert_eq!(
            parse_event(r#"{"event":"shutdown"}"#),
            Some(PlayerEvent::ProcessTerminated)
        );
    }

    #[test]
    fn parse_property_change() {
        assert_eq!(
            parse_event(r#"{"event":"property-change","name":"pause","data":true}"#),
            Some(PlayerEvent::Paused)
        );
        assert_eq!(
            parse_event(r#"{"event":"property-change","name":"pause","data":false}"#),
            Some(PlayerEvent::Resumed)
        );
        assert!(matches!(
            parse_event(r#"{"event":"property-change","name":"duration","data":12.5}"#),
            Some(PlayerEvent::DurationKnown(_))
        ));
        assert!(matches!(
            parse_event(r#"{"event":"property-change","name":"time-pos","data":1.25}"#),
            Some(PlayerEvent::PositionChanged(_))
        ));
        // null data ignored
        assert!(
            parse_event(r#"{"event":"property-change","name":"time-pos","data":null}"#).is_none()
        );
    }

    #[test]
    fn parse_file_loaded_started() {
        assert_eq!(
            parse_event(r#"{"event":"file-loaded"}"#),
            Some(PlayerEvent::Started)
        );
        assert_eq!(
            parse_event(r#"{"event":"playback-restart"}"#),
            Some(PlayerEvent::Started)
        );
    }

    #[test]
    fn response_is_not_an_event() {
        let line = r#"{"error":"success","request_id":3,"data":1}"#;
        assert!(matches!(
            classify_line(line),
            Classified::Response(3, Ok(_))
        ));
        assert!(parse_event(line).is_none());
    }

    #[test]
    fn event_is_not_a_response() {
        let line = r#"{"event":"file-loaded"}"#;
        assert!(matches!(
            classify_line(line),
            Classified::Event(PlayerEvent::Started)
        ));
        assert!(parse_response(line, 0).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn send_command_buffers_event_ahead_of_matching_reply() {
        use std::io::{Read, Write};
        use std::os::unix::net::UnixListener;

        let dir = std::env::temp_dir().join(format!(
            "termplay-ipc-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sock");
        let listener = UnixListener::bind(&path).unwrap();
        let path_client = path.clone();
        let client = std::thread::spawn(move || {
            MpvIpc::connect(&path_client.to_string_lossy(), Duration::from_secs(2)).unwrap()
        });
        let (mut server, _) = listener.accept().unwrap();
        server
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut ipc = client.join().unwrap();

        let server = std::thread::spawn(move || {
            let mut buf = [0u8; 1024];
            let mut got = Vec::new();
            let deadline = Instant::now() + Duration::from_secs(2);
            while Instant::now() < deadline && !got.contains(&b'\n') {
                match server.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => got.extend_from_slice(&buf[..n]),
                    Err(e) if super::is_retryable(e.kind()) => {
                        std::thread::sleep(Duration::from_millis(1));
                    }
                    Err(_) => break,
                }
            }
            let msg = "{\"event\":\"file-loaded\"}\n{\"error\":\"success\",\"request_id\":0}\n";
            let _ = server.write_all(msg.as_bytes());
            let _ = server.flush();
            std::thread::sleep(Duration::from_millis(50));
        });

        let resp = ipc
            .send_command(&[str_arg("get_property"), str_arg("pause")])
            .unwrap();
        assert_eq!(resp["error"], "success");
        assert_eq!(ipc.poll_events(), vec![PlayerEvent::Started]);
        let _ = server.join();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_icy_metadata_stream_title() {
        assert_eq!(
            parse_event(
                r#"{"event":"property-change","name":"metadata","data":{"icy-title":"Song X","icy-name":"Radio"}}"#
            ),
            Some(PlayerEvent::StreamTitle("Song X".into()))
        );
        assert!(
            parse_event(r#"{"event":"property-change","name":"metadata","data":{}}"#).is_none()
        );
    }
}
