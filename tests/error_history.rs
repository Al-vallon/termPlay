use termplay::core::event::AppEvent;
use termplay::core::player::{PlayerError, PlayerEvent};
use termplay::core::state::AppState;
use termplay::core::update::update;

#[test]
fn playback_failure_lands_in_the_session_history() {
    let mut state = AppState::new_mock();
    update(
        &mut state,
        AppEvent::Playback(PlayerEvent::Error(PlayerError::LoadFailed(
            "no audio".into(),
        ))),
    );
    assert_eq!(state.errors.len(), 1);
    assert_eq!(
        state.errors[0].message,
        "playback error: load failed: no audio"
    );
    assert!(AppState::new_mock().errors.is_empty());
}
