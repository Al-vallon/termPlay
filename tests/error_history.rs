#[cfg(test)]
mod tests {
    use crate::core::state::AppState;

    #[test]
    fn error_history_is_empty_and_session_local_by_default() {
        let mut state = AppState::new_mock();
        assert!(state.errors.is_empty());
        state.push_error("test error");
        assert_eq!(state.errors.len(), 1);
        state.errors.clear();
        assert!(state.errors.is_empty());
    }
}
