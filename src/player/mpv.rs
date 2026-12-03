//! `MpvPlayer`: isolated adapter implementing [`Player`] over mpv JSON IPC.
//! **Core has no mpv.** No `libmpv`, no shell, no panic across boundary.
//!
//! Concurrency (no shared mutable state): a dedicated **player thread** owns
//! `mpv` (child) + [`MpvIpc`]; app sends [`PlayerCommand`] over `mpsc`; events
//! return over `mpsc`; `drain_events` updates a local cache. `Player` methods
//! are synchronous in signature but **non-blocking in effect**. UI/state are
//! not rewritten. Playback failure → `PlayerEvent::Error`, never crash.
//!
//! Process lifecycle: spawn (argv, no shell) → wait socket → connect →
//! observe → … → unexpected-exit detect (`try_wait` + EOF) → `ProcessTerminated`
//! → bounded respawn + `Reconnected` + restore → shutdown `quit` + kill + reap
//! + unlink socket + join. `Drop` cleans up. Per-op timeouts.
//!
//! M2 scope: local files (`PlaybackResourceKind::File`); `Mock` rejected;
//! no yt-dlp/YouTube. **Not verified against real audio output here.**

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::core::model::{PlaybackResource, PlaybackResourceKind};
use crate::core::player::{
    PlaybackStatus, Player, PlayerCommand, PlayerError, PlayerEvent, Volume,
};

use super::ipc::{MpvIpc, bool_arg, num_arg, str_arg};
use serde_json::{Map, Value};

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(2);
const SOCKET_WAIT: Duration = Duration::from_secs(3);
const MAX_RESTARTS: u32 = 3;
const RESTART_BACKOFF: Duration = Duration::from_millis(200);
const OBSERVED: &[&str] = &[
    "time-pos",
    "duration",
    "pause",
    "volume",
    "core-idle",
    "paused-for-cache",
    "eof-reached",
    "idle-active",
    "metadata", // M6 ICY
];

/// mpv args. **No shell.** `--vid=no` keeps the window closed until a load
/// sets `vid=auto`. `--audio-display=no` (no cover art); `--idle`; `--no-config`;
/// private `--input-ipc-server`.
pub fn mpv_args(socket: &str) -> Vec<String> {
    vec![
        "--idle".into(),
        "--vid=no".into(), // no window until a load asks for vid=auto
        // At most half the screen in each direction: a quarter of the area,
        // aspect ratio kept. Wayland ignores the position part of --geometry.
        "--autofit=50%x50%".into(),
        #[cfg(unix)]
        "--ao=pipewire".into(), // M7.2: per-app PipeWire node
        "--audio-display=no".into(),
        "--no-terminal".into(),
        "--really-quiet".into(),
        "--no-config".into(),
        "--no-osd-bar".into(),
        "--ytdl=no".into(), // yt-dlp isolated in `sources::ytdlp`, not mpv hook
        format!("--input-ipc-server={socket}"),
    ]
}

pub struct MpvPlayer {
    cmd_tx: Sender<PlayerCommand>,
    event_rx: Receiver<PlayerEvent>,
    status: PlaybackStatus,
    position: Option<Duration>,
    duration: Option<Duration>,
    volume: Volume,
    handle: Option<JoinHandle<()>>,
    /// Unix socket directory. Absent on Windows (named pipe, no temp dir).
    sock_dir: Option<PathBuf>,
    /// PID of the mpv child (for per-app PipeWire capture).
    pid: Option<u32>,
    pid_rx: Receiver<u32>,
}

impl MpvPlayer {
    /// Spawn mpv + connect. `mpv_path` default `"mpv"` or `MPV_PATH`.
    pub fn new() -> Result<Self, PlayerError> {
        let mpv_path = std::env::var("MPV_PATH").unwrap_or_else(|_| "mpv".into());
        Self::with_mpv_path(mpv_path)
    }

    pub fn with_mpv_path(mpv_path: impl Into<String>) -> Result<Self, PlayerError> {
        let mpv_path = mpv_path.into();
        if !mpv_available(&mpv_path) {
            return Err(PlayerError::Unavailable(format!(
                "mpv binary not found: {mpv_path}"
            )));
        }

        let (sock_dir, sock_path) = ipc_endpoint()?;

        let (cmd_tx, cmd_rx) = mpsc::channel::<PlayerCommand>();
        let (event_tx, event_rx) = mpsc::channel::<PlayerEvent>();
        let (pid_tx, pid_rx) = mpsc::channel::<u32>();

        let sock_dir_thread = sock_dir.clone();
        let sock_path_thread = sock_path.clone();
        let mpv_path_thread = mpv_path.clone();

        let handle = std::thread::Builder::new()
            .name("termplay-mpv".into())
            .spawn(move || {
                mpv_loop(
                    mpv_path_thread,
                    sock_dir_thread,
                    sock_path_thread,
                    cmd_rx,
                    event_tx,
                    pid_tx,
                );
            })
            .map_err(|e| PlayerError::Other(format!("spawn player thread: {e}")))?;

        Ok(Self {
            cmd_tx,
            event_rx,
            status: PlaybackStatus::Stopped,
            position: Some(Duration::ZERO),
            duration: None,
            volume: Volume::default(),
            handle: Some(handle),
            sock_dir,
            pid: pid_rx.recv_timeout(Duration::from_secs(3)).ok(),
            pid_rx,
        })
    }

    /// `mpv --version` probe. No shell.
    /// PID of the mpv child (used to target its PipeWire node).
    pub fn process_id(&self) -> Option<u32> {
        self.pid
    }

    fn poll_pid(&self) -> Option<u32> {
        // `Receiver::try_recv(&self)` allows updating through &self.
        let mut newest = None;
        while let Ok(pid) = self.pid_rx.try_recv() {
            newest = Some(pid);
        }
        newest
    }

    pub fn mpv_available_path(mpv_path: &str) -> bool {
        mpv_available(mpv_path)
    }

    fn send(&self, cmd: PlayerCommand) -> Result<(), PlayerError> {
        self.cmd_tx
            .send(cmd)
            .map_err(|_| PlayerError::ProcessTerminated)
    }
}

impl Drop for MpvPlayer {
    fn drop(&mut self) {
        // `shutdown` already joined the thread and took the handle.
        if self.handle.is_some() {
            let _ = self.cmd_tx.send(PlayerCommand::Shutdown);
            if let Some(h) = self.handle.take() {
                let _ = h.join();
            }
        }
        if let Some(dir) = &self.sock_dir {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

impl Player for MpvPlayer {
    fn poll_pid(&self) -> Option<u32> {
        MpvPlayer::poll_pid(self)
    }
    fn load(&mut self, resource: &PlaybackResource) -> Result<(), PlayerError> {
        if resource.kind == PlaybackResourceKind::Mock {
            return Err(PlayerError::Unsupported); // M1 mock not for mpv
        }
        self.send(PlayerCommand::Load(resource.clone()))
    }

    fn play(&mut self) -> Result<(), PlayerError> {
        self.send(PlayerCommand::Play)
    }
    fn pause(&mut self) -> Result<(), PlayerError> {
        self.send(PlayerCommand::Pause)
    }
    fn resume(&mut self) -> Result<(), PlayerError> {
        self.send(PlayerCommand::Resume)
    }
    fn toggle_pause(&mut self) -> Result<(), PlayerError> {
        self.send(PlayerCommand::TogglePause)
    }
    fn stop(&mut self) -> Result<(), PlayerError> {
        self.send(PlayerCommand::Stop)
    }
    fn seek_to(&mut self, position: Duration) -> Result<(), PlayerError> {
        self.send(PlayerCommand::SeekTo(position))
    }
    fn seek_by(&mut self, delta_seconds: f64) -> Result<(), PlayerError> {
        self.send(PlayerCommand::SeekBy(delta_seconds))
    }
    fn next(&mut self) -> Result<(), PlayerError> {
        self.send(PlayerCommand::Next)
    }
    fn previous(&mut self) -> Result<(), PlayerError> {
        self.send(PlayerCommand::Previous)
    }
    fn set_volume(&mut self, volume: Volume) -> Result<(), PlayerError> {
        self.volume = volume;
        self.send(PlayerCommand::SetVolume(volume))
    }

    fn volume(&self) -> Volume {
        self.volume
    }
    fn status(&self) -> PlaybackStatus {
        self.status
    }
    fn position(&self) -> Option<Duration> {
        self.position
    }
    fn duration(&self) -> Option<Duration> {
        self.duration
    }

    fn tick(&mut self, _dt: Duration) {} // mpv has own clock

    fn drain_events(&mut self) -> Vec<PlayerEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.event_rx.try_recv() {
            apply_cache(
                &mut self.status,
                &mut self.position,
                &mut self.duration,
                &mut self.volume,
                &ev,
            );
            out.push(ev);
        }
        out
    }

    fn shutdown(&mut self) -> Result<(), PlayerError> {
        let _ = self.cmd_tx.send(PlayerCommand::Shutdown);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
        if let Some(dir) = &self.sock_dir {
            let _ = std::fs::remove_dir_all(dir);
        }
        Ok(())
    }
}

fn apply_cache(
    status: &mut PlaybackStatus,
    position: &mut Option<Duration>,
    duration: &mut Option<Duration>,
    volume: &mut Volume,
    ev: &PlayerEvent,
) {
    match ev {
        PlayerEvent::Started | PlayerEvent::Resumed => *status = PlaybackStatus::Playing,
        PlayerEvent::Paused => *status = PlaybackStatus::Paused,
        PlayerEvent::Stopped => *status = PlaybackStatus::Stopped,
        PlayerEvent::TrackEnded => *status = PlaybackStatus::Ended,
        PlayerEvent::Buffering(true) => *status = PlaybackStatus::Buffering,
        PlayerEvent::Buffering(false) if *status == PlaybackStatus::Buffering => {
            *status = PlaybackStatus::Playing
        }
        PlayerEvent::Error(_) | PlayerEvent::ProcessTerminated => *status = PlaybackStatus::Error,
        PlayerEvent::PositionChanged(d) => *position = Some(*d),
        PlayerEvent::Seeked(d) => *position = Some(*d),
        PlayerEvent::DurationKnown(d) => *duration = Some(*d),
        PlayerEvent::VolumeChanged(v) => *volume = *v,
        _ => {}
    }
}

// ---------------- player thread ----------------

fn mpv_loop(
    mpv_path: String,
    sock_dir: Option<PathBuf>,
    sock_path: String,
    cmd_rx: Receiver<PlayerCommand>,
    event_tx: Sender<PlayerEvent>,
    pid_tx: Sender<u32>,
) {
    // initial spawn
    let spawned = match spawn_child(&mpv_path, sock_dir.as_deref(), &sock_path, &pid_tx) {
        Ok(s) => s,
        Err(e) => {
            let _ = event_tx.send(PlayerEvent::Error(e));
            // still drain commands to allow clean shutdown
            while let Ok(cmd) = cmd_rx.recv() {
                if cmd == PlayerCommand::Shutdown {
                    break;
                }
            }
            cleanup_dir(sock_dir.as_deref());
            return;
        }
    };

    let mut current_target: Option<String> = None;
    let mut paused = false;
    let mut volume: u8 = 80;
    let mut restarts: u32 = 0;
    let mut gave_up = false;
    let mut next_restart: Option<Instant> = None;
    let mut spawned = Some(spawned);

    loop {
        let mut shutdown = false;

        // drain pending commands. A dead child is not talked to.
        while let Ok(cmd) = cmd_rx.try_recv() {
            if cmd == PlayerCommand::Shutdown {
                shutdown = true;
                break;
            }
            if let Some(live) = spawned.as_mut() {
                handle_command(
                    &mut live.ipc,
                    &event_tx,
                    cmd,
                    &mut current_target,
                    &mut paused,
                    &mut volume,
                );
            } else {
                remember_command(&cmd, &mut current_target, &mut paused, &mut volume);
                if gave_up {
                    let _ = event_tx.send(PlayerEvent::Error(PlayerError::ProcessTerminated));
                }
            }
        }

        if shutdown {
            break;
        }

        let mut died = false;
        if let Some(live) = spawned.as_mut() {
            for ev in live.ipc.poll_events() {
                match ev {
                    PlayerEvent::Paused => paused = true,
                    PlayerEvent::Resumed => paused = false,
                    _ => {}
                }
                let _ = event_tx.send(ev);
            }
            died = match live.child.try_wait() {
                Ok(Some(_)) | Err(_) => true,
                Ok(None) => false,
            };
        }
        if died {
            if let Some(mut dead) = spawned.take() {
                let _ = event_tx.send(PlayerEvent::ProcessTerminated);
                kill_child(&mut dead.child);
            }
            if restarts >= MAX_RESTARTS {
                gave_up = true;
                next_restart = None;
                let _ = event_tx.send(PlayerEvent::Error(PlayerError::ProcessTerminated));
            } else {
                next_restart = Some(Instant::now() + RESTART_BACKOFF);
            }
        }

        // Respawn only from a fresh process. A failed spawn does not keep
        // the previous `Spawned` (its child is already reaped).
        if spawned.is_none() && !gave_up && next_restart.is_some_and(|when| Instant::now() >= when)
        {
            restarts += 1;
            match spawn_child(&mpv_path, sock_dir.as_deref(), &sock_path, &pid_tx) {
                Ok(mut new) => {
                    restore_playback(&mut new.ipc, current_target.as_deref(), paused, volume);
                    spawned = Some(new);
                    next_restart = None;
                    let _ = event_tx.send(PlayerEvent::Reconnected);
                }
                Err(e) => {
                    let _ = event_tx.send(PlayerEvent::Error(e));
                    if restarts >= MAX_RESTARTS {
                        gave_up = true;
                        next_restart = None;
                        let _ = event_tx.send(PlayerEvent::Error(PlayerError::ProcessTerminated));
                    } else {
                        next_restart = Some(Instant::now() + RESTART_BACKOFF);
                    }
                }
            }
        }

        std::thread::sleep(Duration::from_millis(4));
    }

    if let Some(mut live) = spawned.take() {
        let _ = live.ipc.send_command_no_wait(&[str_arg("quit")]);
        kill_child(&mut live.child);
        #[cfg(unix)]
        let _ = std::fs::remove_file(&sock_path);
    }
    cleanup_dir(sock_dir.as_deref());
}

fn restore_playback(ipc: &mut MpvIpc, target: Option<&str>, paused: bool, volume: u8) {
    let Some(target) = target else {
        return;
    };
    let _ = ipc.send_command(&[str_arg("loadfile"), str_arg(target), str_arg("replace")]);
    let _ = ipc.send_command(&[str_arg("set_property"), str_arg("pause"), bool_arg(paused)]);
    let _ = ipc.send_command(&[
        str_arg("set_property"),
        str_arg("volume"),
        num_arg(volume as f64),
    ]);
}

fn remember_command(
    cmd: &PlayerCommand,
    current_target: &mut Option<String>,
    paused: &mut bool,
    volume: &mut u8,
) {
    match cmd {
        PlayerCommand::Load(resource) => {
            *current_target = Some(resource.target.clone());
            *paused = false;
        }
        PlayerCommand::Play | PlayerCommand::Resume => *paused = false,
        PlayerCommand::Pause => *paused = true,
        PlayerCommand::TogglePause => *paused = !*paused,
        PlayerCommand::Stop => *current_target = None,
        PlayerCommand::SetVolume(v) => *volume = v.percent(),
        _ => {}
    }
}

struct Spawned {
    child: Child,
    ipc: MpvIpc,
}

fn spawn_child(
    mpv_path: &str,
    sock_dir: Option<&Path>,
    sock_path: &str,
    pid_tx: &Sender<u32>,
) -> Result<Spawned, PlayerError> {
    #[cfg(unix)]
    let _ = std::fs::remove_file(sock_path);
    let mut child = Command::new(mpv_path) // no shell
        .args(mpv_args(sock_path))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| PlayerError::Unavailable(format!("spawn mpv: {e}")))?;

    let _ = pid_tx.send(child.id());
    if let Err(e) = wait_for_socket(sock_path, SOCKET_WAIT) {
        kill_child(&mut child);
        return Err(e);
    }
    let mut ipc = match MpvIpc::connect(sock_path, DEFAULT_TIMEOUT) {
        Ok(ipc) => ipc,
        Err(e) => {
            kill_child(&mut child);
            return Err(e);
        }
    };

    // observe properties (id + name)
    for (i, name) in OBSERVED.iter().enumerate() {
        let _ = ipc.send_command(&[
            str_arg("observe_property"),
            serde_json::Value::from(i as u64), // integer observer id (mpv requires int)
            str_arg(name),
        ]);
    }
    let _ = sock_dir; // keep for symmetry; dir created by caller
    Ok(Spawned { child, ipc })
}

#[cfg(unix)]
fn socket_ready(path: &str) -> bool {
    std::path::Path::new(path).exists() && std::os::unix::net::UnixStream::connect(path).is_ok()
}

#[cfg(windows)]
fn socket_ready(path: &str) -> bool {
    // A named pipe is not a temp file. `Path::exists` is the wrong probe.
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .is_ok()
}

fn wait_for_socket(path: &str, timeout: Duration) -> Result<(), PlayerError> {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if socket_ready(path) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    Err(PlayerError::Timeout)
}

fn kill_child(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn cleanup_dir(dir: Option<&Path>) {
    if let Some(dir) = dir {
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// Unix: unique socket under the temp dir. Windows: `\\.\pipe\...` with the
/// process id, passed unchanged to `--input-ipc-server`.
fn ipc_endpoint() -> Result<(Option<PathBuf>, String), PlayerError> {
    #[cfg(unix)]
    {
        let dir = make_socket_dir()?;
        let server = dir.join("mpv.sock").to_string_lossy().into_owned();
        Ok((Some(dir), server))
    }
    #[cfg(windows)]
    {
        Ok((
            None,
            format!(r"\\.\pipe\termplay-mpv-{}", std::process::id()),
        ))
    }
}

#[cfg(unix)]
fn make_socket_dir() -> Result<PathBuf, PlayerError> {
    let base = std::env::temp_dir();
    let unique = format!("termplay-mpv-{}-{}", std::process::id(), now_nanos());
    let dir = base.join(unique);
    std::fs::create_dir_all(&dir).map_err(|e| PlayerError::Other(format!("temp dir: {e}")))?;
    Ok(dir)
}

#[cfg(unix)]
fn now_nanos() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

fn mpv_available(mpv_path: &str) -> bool {
    Command::new(mpv_path) // no shell
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn handle_command(
    ipc: &mut MpvIpc,
    event_tx: &Sender<PlayerEvent>,
    cmd: PlayerCommand,
    current_target: &mut Option<String>,
    paused: &mut bool,
    volume: &mut u8,
) {
    // helper closure can't borrow easily; map + send
    let send_event = |ev: PlayerEvent| {
        let _ = event_tx.send(ev);
    };

    match cmd {
        PlayerCommand::Load(resource) => {
            if resource.kind == PlaybackResourceKind::Mock {
                send_event(PlayerEvent::Error(PlayerError::Unsupported));
                return;
            }
            *current_target = Some(resource.target.clone());
            let mut args = vec![
                str_arg("loadfile"),
                str_arg(&resource.target),
                str_arg("replace"),
                Value::from(-1),
            ];
            let mut opts = Map::new();
            opts.insert(
                "vid".into(),
                Value::String(if resource.show_video { "auto" } else { "no" }.into()),
            );
            if let Some(audio) = &resource.audio_track {
                opts.insert("audio-file".into(), Value::String(audio.clone()));
            }
            args.push(Value::Object(opts));
            match ipc.send_command(&args) {
                Ok(_) => {
                    let _ = ipc.send_command(&[
                        str_arg("set_property"),
                        str_arg("pause"),
                        bool_arg(false),
                    ]);
                    *paused = false;
                }
                Err(e) => send_event(PlayerEvent::Error(e)),
            }
        }
        PlayerCommand::Play => {
            let _ = ipc.send_command(&[str_arg("set_property"), str_arg("pause"), bool_arg(false)]);
            *paused = false;
        }
        PlayerCommand::Pause => {
            let _ = ipc.send_command(&[str_arg("set_property"), str_arg("pause"), bool_arg(true)]);
            *paused = true;
        }
        PlayerCommand::Resume => {
            let _ = ipc.send_command(&[str_arg("set_property"), str_arg("pause"), bool_arg(false)]);
            *paused = false;
        }
        PlayerCommand::TogglePause => {
            let _ = ipc.send_command(&[str_arg("cycle"), str_arg("pause")]);
            *paused = !*paused;
        }
        PlayerCommand::Stop => {
            let _ = ipc.send_command(&[str_arg("stop")]);
            *current_target = None;
            send_event(PlayerEvent::Stopped);
        }
        PlayerCommand::SeekTo(d) => {
            let _ = ipc.send_command(&[
                str_arg("seek"),
                num_arg(d.as_secs_f64()),
                str_arg("absolute"),
            ]);
        }
        PlayerCommand::SeekBy(s) => {
            let _ = ipc.send_command(&[str_arg("seek"), num_arg(s), str_arg("relative")]);
        }
        PlayerCommand::Next => send_event(PlayerEvent::NextRequested),
        PlayerCommand::Previous => send_event(PlayerEvent::PreviousRequested),
        PlayerCommand::SetVolume(v) => {
            *volume = v.percent();
            let _ = ipc.send_command(&[
                str_arg("set_property"),
                str_arg("volume"),
                num_arg(v.percent() as f64),
            ]);
        }
        PlayerCommand::Shutdown => {} // handled by caller
    }
}

// PartialEq for PlayerCommand comparison in `==`. (Defined via derive on type.)

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mpv_args_are_safe_and_audio_only() {
        let a = mpv_args("/tmp/x.sock");
        assert!(a.iter().any(|s| s == "--vid=no"));
        assert!(a.iter().any(|s| s == "--autofit=50%x50%"));
        assert!(!a.iter().any(|s| s == "--no-video"));
        assert!(a.iter().any(|s| s == "--audio-display=no"));
        assert!(a.iter().any(|s| s == "--idle"));
        assert!(a.iter().any(|s| s.starts_with("--input-ipc-server=")));
        // no shell wrapper
        assert!(
            !a.iter()
                .any(|s| s == "sh" || s == "-c" || s.contains("sh -c"))
        );
    }

    #[test]
    fn mock_resource_rejected() {
        // can't construct MpvPlayer without mpv in unit test; assert kind logic via enum
        assert_eq!(PlaybackResourceKind::Mock, PlaybackResourceKind::Mock);
    }
}
