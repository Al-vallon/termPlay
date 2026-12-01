//! Per-application PipeWire PCM capture. Targets the mpv child **by PID**
//! (`application.process.id`) found in `pw-dump`, then `pw-record --target <id>`
//! streams f32 mono PCM. No shell. Independent of playback/rendering.

use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

pub struct PcmCapture {
    rx: Receiver<Vec<f32>>,
    cancel: Arc<AtomicBool>,
}

impl Drop for PcmCapture {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::SeqCst);
    }
}

impl PcmCapture {
    /// Spawn capture worker for the given mpv PID.
    pub fn start(pid: u32) -> Self {
        let (tx, rx) = mpsc::channel::<Vec<f32>>();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_thread = cancel.clone();
        let _ = std::thread::Builder::new()
            .name("termplay-capture".into())
            .spawn(move || {
                if cancel_thread.load(Ordering::SeqCst) {
                    return;
                }
                let Some(id) = wait_for_node(pid, Duration::from_secs(12)) else {
                    return;
                };
                let Ok(mut child) = Command::new("pw-record") // no shell
                    .args([
                        "--target",
                        &id.to_string(),
                        "--format=f32",
                        "--rate=44100",
                        "--channels=1",
                        "-",
                    ])
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .spawn()
                else {
                    return;
                };
                let Some(mut out) = child.stdout.take() else {
                    return;
                };
                let mut buf = [0u8; 4];
                let mut chunk = Vec::with_capacity(4096);
                loop {
                    if cancel_thread.load(Ordering::SeqCst) {
                        break;
                    }
                    match out.read_exact(&mut buf) {
                        Ok(()) => {
                            chunk.push(f32::from_le_bytes(buf));
                            if chunk.len() >= 4096 {
                                let _ = tx.send(std::mem::take(&mut chunk));
                                chunk = Vec::with_capacity(4096);
                            }
                        }
                        Err(_) => {
                            if !chunk.is_empty() {
                                let _ = tx.send(std::mem::take(&mut chunk));
                            }
                            break;
                        }
                    }
                }
                let _ = child.kill();
                let _ = child.wait();
            });
        Self { rx, cancel }
    }

    pub fn try_recv(&self) -> Option<Vec<f32>> {
        self.rx.try_recv().ok()
    }
}

/// Find the PipeWire node of the mpv child: Client carries
/// `application.process.id`; the audio Node carries `client.id`.
pub fn find_node_for_pid(pid: u32) -> Option<u32> {
    let out = Command::new("pw-dump")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let objects = json.as_array()?;

    let mut client_id = None;
    for o in objects {
        if o.get("type").and_then(serde_json::Value::as_str) != Some("PipeWire:Interface:Client") {
            continue;
        }
        let props = o.get("info")?.get("props")?;
        let process = props.get("application.process.id")?;
        let matches = match process {
            serde_json::Value::Number(n) => n.as_u64() == Some(pid as u64),
            serde_json::Value::String(v) => v.parse::<u32>().ok() == Some(pid),
            _ => false,
        };
        if matches {
            client_id = o.get("id")?.as_u64().map(|v| v as u32);
            break;
        }
    }
    let client_id = client_id?;

    objects.iter().find_map(|o| {
        if o.get("type").and_then(serde_json::Value::as_str) != Some("PipeWire:Interface:Node") {
            return None;
        }
        let props = o.get("info")?.get("props")?;
        let cid = props.get("client.id")?;
        let matches = match cid {
            serde_json::Value::Number(n) => n.as_u64() == Some(client_id as u64),
            serde_json::Value::String(v) => v.parse::<u32>().ok() == Some(client_id),
            _ => false,
        };
        if matches {
            o.get("id")?.as_u64().map(|v| v as u32)
        } else {
            None
        }
    })
}

fn wait_for_node(pid: u32, timeout: Duration) -> Option<u32> {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if let Some(id) = find_node_for_pid(pid) {
            return Some(id);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn pid_lookup_never_panics() {
        let _ = super::find_node_for_pid(std::process::id());
    }
}
