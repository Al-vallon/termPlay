//! mpv JSON IPC transport (mpv `--input-ipc-server`, Unix socket).
//! No mpv types escape; maps to [`PlayerEvent`]. **No shell.** Timeouts on
//! read/write; `request_id` correlation; async events buffered. Pure helpers
//! (`command_json`, `parse_event`, `parse_response`) are unit-tested.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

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
        "paused-for-cache" | "core-idle" => {
            data.and_then(Value::as_bool).map(PlayerEvent::Buffering)
        }
        "metadata" => parse_icy_title(v), // M6 radio ICY
        _ => None,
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

/// Blocking-ish IPC with read/write timeouts. Reads are nonblocking-drained.
pub struct MpvIpc {
    stream: UnixStream,
    read_buf: Vec<u8>,
    pending_events: Vec<PlayerEvent>,
    next_request_id: u64,
    timeout: Duration,
}

impl MpvIpc {
    pub fn connect(path: &std::path::Path, timeout: Duration) -> Result<Self, PlayerError> {
        let stream = UnixStream::connect(path).map_err(|e| PlayerError::Ipc(e.to_string()))?;
        stream
            .set_read_timeout(Some(Duration::from_millis(50)))
            .map_err(|e| PlayerError::Ipc(e.to_string()))?;
        stream
            .set_write_timeout(Some(timeout))
            .map_err(|e| PlayerError::Ipc(e.to_string()))?;
        Ok(Self {
            stream,
            read_buf: Vec::with_capacity(4096),
            pending_events: Vec::new(),
            next_request_id: 0,
            timeout,
        })
    }

    /// Send a command; wait (with `self.timeout`) for matching `request_id`.
    /// Async events are buffered. Never panics; maps errors to `PlayerError`.
    pub fn send_command(&mut self, args: &[Value]) -> Result<Value, PlayerError> {
        let id = self.next_request_id;
        self.next_request_id = self.next_request_id.wrapping_add(1);

        let mut line = command_json(args, id);
        line.push('\n');
        self.stream
            .write_all(line.as_bytes())
            .map_err(|e| PlayerError::Ipc(e.to_string()))?;
        let _ = self.stream.flush();

        let deadline = Instant::now() + self.timeout;
        loop {
            // Process EVERY line: buffer async events, remember response; do
            // NOT return early dropping lines that follow `request_id`.
            let mut response: Option<Result<Value, PlayerError>> = None;
            for raw in self.drain_lines() {
                if let Some(ev) = parse_event(&raw) {
                    self.pending_events.push(ev);
                }
                if let Some(resp) = parse_response(&raw, id) {
                    response = Some(resp);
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
        self.stream
            .write_all(line.as_bytes())
            .map_err(|e| PlayerError::Ipc(e.to_string()))?;
        let _ = self.stream.flush();
        Ok(())
    }

    /// Read any available complete lines (nonblocking); buffer partials.
    pub fn poll_events(&mut self) -> Vec<PlayerEvent> {
        let mut tmp = [0u8; 4096];
        loop {
            match self.stream.read(&mut tmp) {
                Ok(0) => break, // EOF; caller checks child
                Ok(n) => self.read_buf.extend_from_slice(&tmp[..n]),
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(ref e) if e.kind() == std::io::ErrorKind::TimedOut => break,
                Err(_) => break,
            }
        }
        for raw in self.drain_lines() {
            if let Some(ev) = parse_event(&raw) {
                self.pending_events.push(ev);
            }
        }
        std::mem::take(&mut self.pending_events)
    }

    fn drain_lines(&mut self) -> Vec<String> {
        let mut lines = Vec::new();
        // read available
        let mut tmp = [0u8; 4096];
        loop {
            match self.stream.read(&mut tmp) {
                Ok(0) => break,
                Ok(n) => self.read_buf.extend_from_slice(&tmp[..n]),
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(ref e) if e.kind() == std::io::ErrorKind::TimedOut => break,
                Err(_) => break,
            }
        }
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
