//! Real-mpv adapter integration test (M2). **Requires** mpv binary + a real
//! audio file. `#[ignore]` so `cargo test` (no mpv/audio) stays green; run:
//!   cargo test --test mpv_real -- --ignored --nocapture
//! Verifies **IPC + events + no crash + cleanup**, NOT audible audio output
//! (no guaranteed audio device in CI). Honest scope.

#![cfg(unix)]

use std::time::{Duration, Instant};

use termplay::core::player::{Player, PlayerEvent};
use termplay::player::MpvPlayer;
use termplay::sources::LocalSource;

#[test]
#[ignore = "requires mpv binary + real audio file; no audio device guaranteed"]
fn real_mpv_ipc_load_and_events() {
    let path =
        std::env::var("TERMPLAY_TEST_AUDIO").unwrap_or_else(|_| "/tmp/opencode/sine.wav".into());
    if !std::path::Path::new(&path).exists() {
        eprintln!("skipping: no test audio at {path}");
        return;
    }

    assert!(
        MpvPlayer::mpv_available_path(&std::env::var("MPV_PATH").unwrap_or_else(|_| "mpv".into())),
        "mpv binary required"
    );

    let mut player = MpvPlayer::new().expect("spawn mpv");

    let resource = LocalSource::resource_for(&path).expect("local resource");
    player.load(&resource).expect("load queued");

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut got_started = false;
    let mut got_duration = false;
    let mut got_error = false;

    while Instant::now() < deadline {
        for ev in player.drain_events() {
            eprintln!("event: {ev:?}");
            match ev {
                PlayerEvent::Started => got_started = true,
                PlayerEvent::DurationKnown(_) => got_duration = true,
                PlayerEvent::Error(_) => got_error = true,
                _ => {}
            }
        }
        if got_started && got_duration {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }

    // cleanup + no crash regardless
    player.shutdown().expect("shutdown");

    eprintln!("got_started={got_started} got_duration={got_duration} got_error={got_error}");
    assert!(got_started, "expected Started (file-loaded) from mpv IPC");
    assert!(got_duration, "expected DurationKnown from mpv IPC");
}
