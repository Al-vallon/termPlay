//! Search and load session. Owns the pager, the generation counters and the
//! cancellation flags so the event loop only submits, applies and polls.

use std::sync::mpsc;
use std::time::Instant;

use crate::app_search::{SearchPager, YOUTUBE_PAGE_SIZE, YOUTUBE_PREFETCH};
use crate::core::event::{AppEvent, PlayerCommand};
use crate::core::model::Track;
use crate::core::player::{Player, PlayerError, PlayerEvent};
use crate::core::state::AppState;
use crate::core::update::update;
use crate::sources::ytdlp::Cancellation;
use crate::sources::{is_playlist_url, is_text_search, is_unresolved_youtube, is_youtube_url};

pub struct PlaybackSession {
    search_tx: mpsc::Sender<SearchResult>,
    search_rx: mpsc::Receiver<SearchResult>,
    load_rx: mpsc::Receiver<LoadOutcome>,
    load_gate: LoadGate,
    search_generation: u64,
    search_cancel: Cancellation,
    pager: SearchPager,
    base_library: Vec<Track>,
}

impl PlaybackSession {
    pub fn new(base_library: Vec<Track>) -> Self {
        let (search_tx, search_rx) = mpsc::channel();
        let (load_tx, load_rx) = mpsc::channel();
        Self {
            search_tx,
            search_rx,
            load_rx,
            load_gate: LoadGate::new(load_tx),
            search_generation: 0,
            search_cancel: Cancellation::new(),
            pager: SearchPager::default(),
            base_library,
        }
    }

    pub fn submit_search(&mut self, state: &mut AppState) {
        let query = state.search_query.trim().to_string();
        if query.is_empty() || crate::core::update::is_help_query(&query) {
            return;
        }
        self.search_cancel.cancel();
        self.search_generation = self.search_generation.wrapping_add(1);
        let job_cancel = Cancellation::new();
        self.search_cancel = job_cancel.clone();
        self.pager.start(query.clone());
        state.status_line = format!("searching '{query}'…");
        spawn_search(
            self.search_tx.clone(),
            self.search_generation,
            job_cancel,
            query,
            1,
            YOUTUBE_PAGE_SIZE,
            false,
        );
    }

    pub fn apply(
        &mut self,
        commands: Vec<PlayerCommand>,
        player: &mut Box<dyn Player>,
        show_video: bool,
    ) {
        for command in commands {
            match command {
                PlayerCommand::Load(resource) => {
                    let (generation, cancel) = self.load_gate.bump();
                    resolve_for_player_async(
                        resource,
                        generation,
                        cancel,
                        &self.load_gate.tx,
                        show_video,
                    );
                }
                PlayerCommand::Play => {
                    let _ = player.play();
                }
                PlayerCommand::Pause => {
                    let _ = player.pause();
                }
                PlayerCommand::Resume => {
                    let _ = player.resume();
                }
                PlayerCommand::TogglePause => {
                    let _ = player.toggle_pause();
                }
                PlayerCommand::Stop => {
                    let _ = player.stop();
                }
                PlayerCommand::SeekTo(position) => {
                    let _ = player.seek_to(position);
                }
                PlayerCommand::SeekBy(seconds) => {
                    let _ = player.seek_by(seconds);
                }
                PlayerCommand::Next => {
                    let _ = player.next();
                }
                PlayerCommand::Previous => {
                    let _ = player.previous();
                }
                PlayerCommand::SetVolume(volume) => {
                    let _ = player.set_volume(volume);
                }
                PlayerCommand::Shutdown => {
                    let _ = player.shutdown();
                }
            }
        }
    }

    /// Resolved loads first, then search pages, then the next page if the
    /// selection is near the end of the current results.
    pub fn poll(&mut self, state: &mut AppState, player: &mut Box<dyn Player>) {
        let loads: Vec<LoadOutcome> = std::iter::from_fn(|| self.load_rx.try_recv().ok()).collect();
        for message in loads {
            if message.generation != self.load_gate.generation {
                continue;
            }
            match message.result {
                Ok(resource) => {
                    if let Err(error) = player.load(&resource) {
                        self.report_player_error(state, player, error);
                    }
                }
                Err(error) => self.report_player_error(state, player, error),
            }
        }

        let results: Vec<SearchResult> =
            std::iter::from_fn(|| self.search_rx.try_recv().ok()).collect();
        for result in results {
            if result.generation != self.search_generation {
                continue;
            }
            if result.append {
                apply_search_page(state, &mut self.pager, result);
            } else {
                apply_search_result(state, result, &self.base_library, &mut self.pager);
            }
        }
        self.maybe_load_more(state);
    }

    pub fn cancel(&self) {
        self.search_cancel.cancel();
        self.load_gate.cancel.cancel();
    }

    fn report_player_error(
        &mut self,
        state: &mut AppState,
        player: &mut Box<dyn Player>,
        error: PlayerError,
    ) {
        let effects = update(state, AppEvent::Playback(PlayerEvent::Error(error)));
        self.apply(effects.player, player, state.display_video);
    }

    fn maybe_load_more(&mut self, state: &mut AppState) {
        if !self.pager.can_load_more(Instant::now()) {
            return;
        }
        if state.origin != crate::core::state::LibraryOrigin::YouTube {
            return;
        }
        if state.results_query != self.pager.query || !is_text_search(&self.pager.query) {
            return;
        }
        let count = state.library.len();
        if count == 0 || state.queue.selected + YOUTUBE_PREFETCH < count {
            return;
        }
        let start = self.pager.loaded + 1;
        if start > crate::sources::ytdlp::SEARCH_HARD_CAP {
            self.pager.exhausted = true;
            return;
        }
        let end = (start + YOUTUBE_PAGE_SIZE - 1).min(crate::sources::ytdlp::SEARCH_HARD_CAP);
        self.pager.loading = true;
        state.status_line = format!("loading more… ({count} so far)");
        spawn_search(
            self.search_tx.clone(),
            self.search_generation,
            self.search_cancel.clone(),
            self.pager.query.clone(),
            start,
            end,
            true,
        );
    }
}

struct LoadOutcome {
    generation: u64,
    result: Result<crate::core::model::PlaybackResource, PlayerError>,
}

struct LoadGate {
    generation: u64,
    cancel: Cancellation,
    tx: mpsc::Sender<LoadOutcome>,
}

impl LoadGate {
    fn new(tx: mpsc::Sender<LoadOutcome>) -> Self {
        Self {
            generation: 0,
            cancel: Cancellation::new(),
            tx,
        }
    }

    fn bump(&mut self) -> (u64, Cancellation) {
        self.cancel.cancel();
        self.generation = self.generation.wrapping_add(1);
        let cancel = Cancellation::new();
        self.cancel = cancel.clone();
        (self.generation, cancel)
    }
}

fn is_playable_audio(resource: &crate::core::model::PlaybackResource) -> bool {
    let target = resource.target.trim();
    !target.is_empty() && !is_unresolved_youtube(target)
}

fn resolve_for_player_async(
    resource: crate::core::model::PlaybackResource,
    generation: u64,
    cancel: Cancellation,
    tx: &mpsc::Sender<LoadOutcome>,
    show_video: bool,
) {
    use crate::core::model::PlaybackResourceKind;
    if resource.kind == PlaybackResourceKind::Url && is_unresolved_youtube(&resource.target) {
        let tx = tx.clone();
        let _ = std::thread::Builder::new()
            .name("termplay-resolve".into())
            .spawn(move || {
                if cancel.is_cancelled() {
                    return;
                }
                let ytdlp = crate::sources::ytdlp::YtDlp::new();
                let result = if show_video {
                    match ytdlp.resolve_video_with_cancel(&resource.target, &cancel) {
                        Ok(resolved) if is_playable_audio(&resolved) => Ok(resolved),
                        Ok(_) => Err(PlayerError::LoadFailed(
                            "yt-dlp did not return a playable video URL".into(),
                        )),
                        Err(error) => Err(error),
                    }
                } else {
                    match ytdlp.resolve_audio_with_cancel(&resource.target, &cancel) {
                        Ok(resolved) if is_playable_audio(&resolved) => Ok(resolved),
                        Ok(_) => Err(PlayerError::LoadFailed(
                            "yt-dlp did not return a playable audio URL".into(),
                        )),
                        Err(error) => Err(error),
                    }
                };
                if !cancel.is_cancelled() {
                    let _ = tx.send(LoadOutcome { generation, result });
                }
            });
    } else {
        let mut resource = resource;
        if show_video && resource.kind == PlaybackResourceKind::File {
            resource.show_video = true;
        }
        let _ = tx.send(LoadOutcome {
            generation,
            result: Ok(resource),
        });
    }
}

struct SearchResult {
    generation: u64,
    query: String,
    tracks: Vec<Track>,
    from_youtube: bool,
    append: bool,
    failed: bool,
}

fn search_worker(query: &str, cancel: &Cancellation) -> (Vec<Track>, bool) {
    if cancel.is_cancelled() {
        return (Vec::new(), false);
    }
    if is_youtube_url(query) {
        let source = crate::sources::YouTubeSource::new(query);
        if is_playlist_url(query) {
            match source.resolve_playlist_with_cancel(query, cancel) {
                Ok(playlist) => (
                    playlist
                        .entries
                        .into_iter()
                        .map(|entry| entry.track)
                        .collect(),
                    true,
                ),
                Err(_) => (Vec::new(), true),
            }
        } else {
            (
                crate::sources::Source::tracks(&source).unwrap_or_default(),
                true,
            )
        }
    } else if query.starts_with("ytsearch") || query.starts_with("yt-search") {
        let source = crate::sources::YouTubeSource::new("");
        let query = query.split_once(':').map(|part| part.1).unwrap_or(query);
        (
            source
                .search_limit_with_cancel(query, YOUTUBE_PAGE_SIZE, cancel)
                .unwrap_or_default(),
            true,
        )
    } else {
        let source = crate::sources::YouTubeSource::new("");
        match source.search_limit_with_cancel(query, YOUTUBE_PAGE_SIZE, cancel) {
            Ok(tracks) if !tracks.is_empty() => (tracks, true),
            _ => (Vec::new(), false),
        }
    }
}

fn apply_search_result(
    state: &mut AppState,
    result: SearchResult,
    base_library: &[Track],
    pager: &mut SearchPager,
) {
    let mut tracks = result.tracks;
    if tracks.is_empty() && !result.from_youtube {
        tracks = local_filter(base_library, &result.query);
    }
    if tracks.is_empty() {
        pager.loading = false;
        pager.exhausted = true;
        state.status_line = if result.from_youtube && is_playlist_url(&result.query) {
            "playlist unavailable".into()
        } else {
            format!("no results for '{}'", result.query)
        };
        return;
    }

    state.results_query = result.query.clone();
    state.replace_library(tracks, "search-q");
    let playlist = result.from_youtube && is_playlist_url(&result.query);
    state.origin = if playlist {
        crate::core::state::LibraryOrigin::Playlist
    } else if result.from_youtube {
        crate::core::state::LibraryOrigin::YouTube
    } else {
        crate::core::state::LibraryOrigin::Local
    };

    let count = state.library.len();
    state.status_line = if playlist {
        format!("playlist: {count} tracks")
    } else if result.from_youtube {
        if is_text_search(&result.query) && count >= YOUTUBE_PAGE_SIZE {
            format!(
                "youtube: {count} result(s) for '{}' — scroll for more",
                result.query
            )
        } else {
            format!("youtube: {count} result(s) for '{}'", result.query)
        }
    } else {
        format!("local: {count} result(s) for '{}'", result.query)
    };
    pager.first_page_applied(count);
    if result.from_youtube && is_text_search(&result.query) {
        pager.query = result.query;
    }
}

fn local_filter(library: &[Track], query: &str) -> Vec<Track> {
    let query = query.to_lowercase();
    library
        .iter()
        .filter(|track| {
            track.title.to_lowercase().contains(&query)
                || track.artist_line().to_lowercase().contains(&query)
                || track
                    .album
                    .as_deref()
                    .unwrap_or("")
                    .to_lowercase()
                    .contains(&query)
        })
        .cloned()
        .collect()
}

fn spawn_search(
    tx: mpsc::Sender<SearchResult>,
    generation: u64,
    cancel: Cancellation,
    query: String,
    start: usize,
    end: usize,
    append: bool,
) {
    let _ = std::thread::Builder::new()
        .name("termplay-search".into())
        .spawn(move || {
            let (tracks, from_youtube, failed) = if append {
                let source = crate::sources::YouTubeSource::new("");
                match source.search_page_with_cancel(&query, start, end, &cancel) {
                    Ok(tracks) => (tracks, true, false),
                    Err(_) => (Vec::new(), true, true),
                }
            } else {
                let (tracks, from_youtube) = search_worker(&query, &cancel);
                (tracks, from_youtube, false)
            };
            if !cancel.is_cancelled() {
                let _ = tx.send(SearchResult {
                    generation,
                    query,
                    tracks,
                    from_youtube,
                    append,
                    failed,
                });
            }
        });
}

fn apply_search_page(state: &mut AppState, pager: &mut SearchPager, result: SearchResult) {
    if result.failed {
        if pager.page_failed() {
            state.status_line = format!("youtube: {} result(s)", state.library.len());
        } else {
            state.status_line = format!("youtube: {} result(s) — retrying…", state.library.len());
        }
        return;
    }
    let got = result.tracks.len();
    state.append_library(result.tracks, "search-q");
    pager.page_applied(got, crate::sources::ytdlp::SEARCH_HARD_CAP);
    let total = state.library.len();
    state.status_line = if pager.exhausted {
        format!("youtube: {total} result(s) for '{}'", result.query)
    } else {
        format!(
            "youtube: {total} result(s) for '{}' — scroll for more",
            result.query
        )
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::{PlaybackResource, PlaybackResourceKind};

    #[test]
    fn youtube_page_is_not_playable() {
        let page = PlaybackResource {
            kind: PlaybackResourceKind::Url,
            target: "https://www.youtube.com/watch?v=abc".into(),
            duration: None,
            temporary: true,
            show_video: false,
            audio_track: None,
        };
        assert!(is_unresolved_youtube(&page.target));
        assert!(!is_playable_audio(&page));
    }

    #[test]
    fn stale_generation_is_not_current() {
        let mut gate = LoadGate::new(mpsc::channel().0);
        let (first, _) = gate.bump();
        let (second, _) = gate.bump();
        assert_ne!(first, gate.generation);
        assert_eq!(second, gate.generation);
    }

    #[test]
    fn local_filter_matches_title_artist_or_album() {
        let library = AppState::new_mock().library;
        let title = library[0].title.clone();
        let found = local_filter(&library, &title);
        assert!(found.iter().any(|track| track.title == title));
    }
}
