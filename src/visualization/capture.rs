//! Per-application PipeWire PCM capture. `pw-record` is a capture stream: if its
//! target is not a source, WirePlumber connects it to the default microphone.
//! We start it with `--target 0` (do not link) and `pw-link` only mpv's playback
//! ports into it. No shell. Independent of playback/rendering.

use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

/// Why capture is or isn't producing PCM. Shown in the spectrum area.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureStatus {
    Starting,
    Live(u32),
    Failed(String),
}

pub struct PcmCapture {
    rx: Receiver<Vec<f32>>,
    status_rx: Receiver<CaptureStatus>,
    status: CaptureStatus,
    cancel: Arc<AtomicBool>,
    /// `pw-record` pid. Dropped captures are killed so the mic indicator goes away.
    record_pid: Arc<AtomicU32>,
}

impl Drop for PcmCapture {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::SeqCst);
        let pid = self.record_pid.load(Ordering::SeqCst);
        if pid != 0 {
            let _ = Command::new("kill")
                .args(["-s", "TERM", &pid.to_string()])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
}

impl PcmCapture {
    /// Spawn capture worker for the given mpv PID.
    /// Missing `pw-dump` / `pw-record` fails immediately with a visible status.
    pub fn start(pid: u32) -> Self {
        let (tx, rx) = mpsc::channel::<Vec<f32>>();
        let (status_tx, status_rx) = mpsc::channel::<CaptureStatus>();
        let cancel = Arc::new(AtomicBool::new(false));
        let record_pid = Arc::new(AtomicU32::new(0));
        if let Some(reason) = missing_pipewire_tool() {
            let _ = status_tx.send(CaptureStatus::Failed(reason));
            return Self {
                rx,
                status_rx,
                status: CaptureStatus::Starting,
                cancel,
                record_pid,
            };
        }
        let cancel_thread = cancel.clone();
        let record_pid_thread = record_pid.clone();
        let _ = std::thread::Builder::new()
            .name("termplay-capture".into())
            .spawn(move || {
                if cancel_thread.load(Ordering::SeqCst) {
                    return;
                }
                let _ = status_tx.send(CaptureStatus::Starting);
                // Playback ports exist only while mpv is actually playing.
                let Some(outputs) =
                    wait_for_ports(pid, "Stream/Output/Audio", "out", &cancel_thread)
                else {
                    return;
                };
                // `--target 0` means "do not link". Without it, WirePlumber
                // opens the default source: the microphone.
                let Ok(mut child) = Command::new("pw-record") // no shell
                    .args([
                        "--target",
                        "0",
                        "--raw",
                        "--format",
                        "f32",
                        "--rate",
                        "44100",
                        "--channels",
                        "1",
                        "-",
                    ])
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .spawn()
                else {
                    if !cancel_thread.load(Ordering::SeqCst) {
                        let _ = status_tx
                            .send(CaptureStatus::Failed("pw-record failed to start".into()));
                    }
                    return;
                };
                record_pid_thread.store(child.id(), Ordering::SeqCst);
                let Some(inputs) =
                    wait_for_ports(child.id(), "Stream/Input/Audio", "in", &cancel_thread)
                else {
                    let _ = child.kill();
                    let _ = child.wait();
                    return;
                };
                if !link_playback_to_capture(&outputs, &inputs) {
                    if !cancel_thread.load(Ordering::SeqCst) {
                        let _ = status_tx.send(CaptureStatus::Failed(
                            "could not tap mpv output; microphone left closed".into(),
                        ));
                    }
                    let _ = child.kill();
                    let _ = child.wait();
                    return;
                }
                let _ = status_tx.send(CaptureStatus::Live(outputs[0].id));
                let Some(mut out) = child.stdout.take() else {
                    let _ = child.kill();
                    let _ = child.wait();
                    if !cancel_thread.load(Ordering::SeqCst) {
                        let _ = status_tx.send(CaptureStatus::Failed(
                            "pw-record produced no audio stream".into(),
                        ));
                    }
                    return;
                };
                let mut raw = Vec::with_capacity(8192);
                let mut tmp = [0u8; 4096];
                let mut header_done = false;
                loop {
                    if cancel_thread.load(Ordering::SeqCst) {
                        break;
                    }
                    match out.read(&mut tmp) {
                        Ok(0) => {
                            if !cancel_thread.load(Ordering::SeqCst) {
                                let _ =
                                    status_tx.send(CaptureStatus::Failed("pw-record ended".into()));
                            }
                            break;
                        }
                        Ok(n) => {
                            raw.extend_from_slice(&tmp[..n]);
                            if !header_done {
                                header_done = skip_wav_header(&mut raw);
                                if !header_done && raw.len() < 256 {
                                    continue;
                                }
                                header_done = true;
                            }
                            while raw.len() >= 4 * 512 {
                                let bytes: Vec<u8> = raw.drain(..4 * 512).collect();
                                let chunk: Vec<f32> = bytes
                                    .chunks_exact(4)
                                    .map(|s| f32::from_le_bytes([s[0], s[1], s[2], s[3]]))
                                    .collect();
                                let _ = tx.send(chunk);
                            }
                        }
                        Err(_) => {
                            if !cancel_thread.load(Ordering::SeqCst) {
                                let _ =
                                    status_tx.send(CaptureStatus::Failed("pw-record ended".into()));
                            }
                            break;
                        }
                    }
                }
                let _ = child.kill();
                let _ = child.wait();
            });
        Self {
            rx,
            status_rx,
            status: CaptureStatus::Starting,
            cancel,
            record_pid,
        }
    }

    pub fn try_recv(&self) -> Option<Vec<f32>> {
        self.rx.try_recv().ok()
    }

    /// Latest status. A failure stays until this capture is dropped.
    pub fn poll_status(&mut self) -> CaptureStatus {
        while let Ok(status) = self.status_rx.try_recv() {
            self.status = status;
        }
        self.status.clone()
    }
}

/// `pw-dump` and `pw-record` must both be executable. No shell.
pub fn missing_pipewire_tool() -> Option<String> {
    for bin in ["pw-dump", "pw-record", "pw-link"] {
        if !tool_present(bin) {
            return Some(format!(
                "{bin} not found — PipeWire tools missing; spectrum stays simulated"
            ));
        }
    }
    None
}

fn tool_present(bin: &str) -> bool {
    match Command::new(bin)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
    {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(_) => false,
        Ok(_) => true,
    }
}

/// `pw-record` writes a WAV container. Drop it so the samples are raw f32 PCM.
/// Returns false while the header is still incomplete.
fn skip_wav_header(buf: &mut Vec<u8>) -> bool {
    if buf.len() < 12 {
        return false;
    }
    if &buf[..4] != b"RIFF" {
        return true;
    }
    let mut i = 12usize;
    while i + 8 <= buf.len() {
        let id = &buf[i..i + 4];
        let size = u32::from_le_bytes([buf[i + 4], buf[i + 5], buf[i + 6], buf[i + 7]]) as usize;
        if id == b"data" {
            let start = i + 8;
            if start > buf.len() {
                return false;
            }
            buf.drain(..start);
            return true;
        }
        let next = i + 8 + size + (size % 2);
        if next > buf.len() {
            return false;
        }
        i = next;
    }
    false
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Port {
    id: u32,
    /// `FL`, `FR`, `MONO`, … taken from `port.name`.
    channel: String,
}

/// Playback node of the mpv child, if it currently has one.
pub fn find_node_for_pid(pid: u32) -> Option<u32> {
    let dump = pw_dump()?;
    let port = ports_for_pid(&dump, pid, "Stream/Output/Audio", "out")
        .into_iter()
        .next()?;
    node_id_of_port(&dump, port.id)
}

fn node_id_of_port(dump: &serde_json::Value, port_id: u32) -> Option<u32> {
    for o in dump.as_array()? {
        if o.get("id")?.as_u64()? != port_id as u64 {
            continue;
        }
        let node = o.get("info")?.get("props")?.get("node.id")?;
        return json_u32(node);
    }
    None
}

fn wait_for_ports(
    pid: u32,
    class: &str,
    direction: &str,
    cancel: &AtomicBool,
) -> Option<Vec<Port>> {
    // mpv creates its audio node only once playback starts, not while idle.
    loop {
        if cancel.load(Ordering::SeqCst) {
            return None;
        }
        if let Some(dump) = pw_dump() {
            let ports = ports_for_pid(&dump, pid, class, direction);
            if !ports.is_empty() {
                return Some(ports);
            }
        }
        let slice = Instant::now() + Duration::from_millis(200);
        while Instant::now() < slice {
            if cancel.load(Ordering::SeqCst) {
                return None;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

fn pw_dump() -> Option<serde_json::Value> {
    let out = Command::new("pw-dump")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    serde_json::from_slice(&out.stdout).ok()
}

/// Output ports of a playback stream, or input ports of a capture stream,
/// owned by `pid`. A microphone (`Audio/Source`) never matches.
fn ports_for_pid(dump: &serde_json::Value, pid: u32, class: &str, direction: &str) -> Vec<Port> {
    let Some(objects) = dump.as_array() else {
        return Vec::new();
    };
    let clients: Vec<u32> = objects
        .iter()
        .filter_map(|o| {
            if o.get("type").and_then(serde_json::Value::as_str)
                != Some("PipeWire:Interface:Client")
            {
                return None;
            }
            let props = o.get("info")?.get("props")?;
            let process = props.get("application.process.id")?;
            if json_u32(process) == Some(pid) {
                json_u32(o.get("id")?)
            } else {
                None
            }
        })
        .collect();
    if clients.is_empty() {
        return Vec::new();
    }
    let nodes: Vec<u32> = objects
        .iter()
        .filter_map(|o| {
            if o.get("type").and_then(serde_json::Value::as_str) != Some("PipeWire:Interface:Node")
            {
                return None;
            }
            let props = o.get("info")?.get("props")?;
            let cid = json_u32(props.get("client.id")?)?;
            if !clients.contains(&cid) {
                return None;
            }
            if props.get("media.class").and_then(serde_json::Value::as_str) != Some(class) {
                return None;
            }
            json_u32(o.get("id")?)
        })
        .collect();
    objects
        .iter()
        .filter_map(|o| {
            if o.get("type").and_then(serde_json::Value::as_str) != Some("PipeWire:Interface:Port")
            {
                return None;
            }
            let props = o.get("info")?.get("props")?;
            let node = json_u32(props.get("node.id")?)?;
            if !nodes.contains(&node) {
                return None;
            }
            if props
                .get("port.direction")
                .and_then(serde_json::Value::as_str)
                != Some(direction)
            {
                return None;
            }
            let name = props
                .get("port.name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let channel = name.rsplit('_').next().unwrap_or("").to_ascii_uppercase();
            Some(Port {
                id: json_u32(o.get("id")?)?,
                channel,
            })
        })
        .collect()
}

fn json_u32(value: &serde_json::Value) -> Option<u32> {
    match value {
        serde_json::Value::Number(n) => n.as_u64().and_then(|v| u32::try_from(v).ok()),
        serde_json::Value::String(v) => v.parse().ok(),
        _ => None,
    }
}

/// Connect mpv playback ports to the capture stream. A mono capture takes the
/// left channel. Never links a hardware source.
fn link_playback_to_capture(outputs: &[Port], inputs: &[Port]) -> bool {
    let pairs = link_plan(outputs, inputs);
    if pairs.is_empty() {
        return false;
    }
    let mut linked = false;
    for (output, input) in pairs {
        let ok = Command::new("pw-link")
            .args([output.to_string(), input.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        linked |= ok;
    }
    linked
}

fn link_plan(outputs: &[Port], inputs: &[Port]) -> Vec<(u32, u32)> {
    let mut pairs = Vec::new();
    for input in inputs {
        let matched = if input.channel == "MONO" {
            outputs
                .iter()
                .find(|o| o.channel == "FL")
                .or_else(|| outputs.first())
        } else {
            outputs.iter().find(|o| o.channel == input.channel)
        };
        if let Some(output) = matched {
            pairs.push((output.id, input.id));
        }
    }
    if pairs.is_empty() {
        pairs.extend(outputs.iter().zip(inputs).map(|(o, i)| (o.id, i.id)));
    }
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pid_lookup_never_panics() {
        let _ = super::find_node_for_pid(std::process::id());
    }

    #[test]
    fn missing_tool_is_detected() {
        assert!(!super::tool_present("termplay-no-such-pipewire-tool"));
    }

    #[test]
    fn playback_ports_ignore_the_microphone() {
        let dump = serde_json::json!([
            {"id": 1, "type": "PipeWire:Interface:Client", "info": {"props": {"application.process.id": 42}}},
            {"id": 2, "type": "PipeWire:Interface:Node", "info": {"props": {"client.id": 1, "media.class": "Stream/Output/Audio"}}},
            {"id": 3, "type": "PipeWire:Interface:Node", "info": {"props": {"client.id": 1, "media.class": "Audio/Source"}}},
            {"id": 10, "type": "PipeWire:Interface:Port", "info": {"props": {"node.id": 2, "port.direction": "out", "port.name": "output_FL"}}},
            {"id": 11, "type": "PipeWire:Interface:Port", "info": {"props": {"node.id": 2, "port.direction": "out", "port.name": "output_FR"}}},
            {"id": 12, "type": "PipeWire:Interface:Port", "info": {"props": {"node.id": 3, "port.direction": "out", "port.name": "capture_FL"}}}
        ]);
        let ports = ports_for_pid(&dump, 42, "Stream/Output/Audio", "out");
        assert_eq!(
            ports,
            vec![
                Port {
                    id: 10,
                    channel: "FL".into()
                },
                Port {
                    id: 11,
                    channel: "FR".into()
                },
            ]
        );
        let capture = vec![Port {
            id: 90,
            channel: "MONO".into(),
        }];
        assert_eq!(link_plan(&ports, &capture), vec![(10, 90)]);
        assert!(
            ports_for_pid(&dump, 42, "Stream/Output/Audio", "out")
                .iter()
                .all(|p| p.id != 12)
        );
    }
}
