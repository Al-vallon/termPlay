//! Queue operations (pure). Queue selection is independent of what is playing.

use crate::core::model::{QueueEntry, QueueEntryId, Track, TrackId};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Queue {
    pub entries: Vec<QueueEntry>,
    /// Index of the highlighted entry (keyboard selection).
    pub selected: usize,
    /// Index of the currently playing entry, if any.
    pub current: Option<usize>,
}

impl Queue {
    pub fn new(entries: Vec<QueueEntry>) -> Self {
        Self {
            entries,
            selected: 0,
            current: None,
        }
    }

    pub fn from_tracks(tracks: &[Track], id_prefix: &str) -> Self {
        let entries = tracks
            .iter()
            .enumerate()
            .map(|(index, track)| QueueEntry {
                id: QueueEntryId(format!("{id_prefix}-{index}")),
                track: track.clone(),
            })
            .collect();
        Self::new(entries)
    }

    /// Append tracks without duplicating track IDs, preserving selection and
    /// the currently playing entry.
    pub fn append_tracks(&mut self, tracks: Vec<Track>, id_prefix: &str) -> Vec<Track> {
        let mut seen: std::collections::HashSet<TrackId> =
            self.entries.iter().map(|entry| entry.track.id.clone()).collect();
        let mut appended = Vec::new();

        for track in tracks {
            if !seen.insert(track.id.clone()) {
                continue;
            }
            let index = self.entries.len();
            self.entries.push(QueueEntry {
                id: QueueEntryId(format!("{id_prefix}-{index}")),
                track: track.clone(),
            });
            appended.push(track);
        }

        appended
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn selected_entry(&self) -> Option<&QueueEntry> {
        self.entries.get(self.selected)
    }

    pub fn current_entry(&self) -> Option<&QueueEntry> {
        self.current.and_then(|i| self.entries.get(i))
    }

    /// Move highlighted selection up (saturating).
    pub fn select_up(&mut self) {
        self.selected = self.selected.saturating_sub(1);
    }

    /// Move highlighted selection down (saturating).
    pub fn select_down(&mut self) {
        if !self.entries.is_empty() && self.selected + 1 < self.entries.len() {
            self.selected += 1;
        }
    }

    pub fn select(&mut self, index: usize) {
        if index < self.entries.len() {
            self.selected = index;
        }
    }

    /// Mark the currently selected entry as playing. Returns its id.
    pub fn select_current_from_selected(&mut self) -> Option<QueueEntryId> {
        if self.entries.is_empty() {
            self.current = None;
            return None;
        }
        self.current = Some(self.selected);
        self.entries.get(self.selected).map(|e| e.id.clone())
    }

    /// Advance `current` to the next entry. Returns new current id.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Option<QueueEntryId> {
        if self.entries.is_empty() {
            self.current = None;
            return None;
        }
        let next = match self.current {
            Some(i) => i + 1,
            None => 0,
        };
        if next >= self.entries.len() {
            self.current = None;
            return None;
        }
        self.current = Some(next);
        self.selected = next;
        self.entries.get(next).map(|e| e.id.clone())
    }

    /// Move `current` to the previous entry. Returns new current id.
    pub fn previous(&mut self) -> Option<QueueEntryId> {
        if self.entries.is_empty() {
            self.current = None;
            return None;
        }
        let prev = match self.current {
            Some(0) | None => 0,
            Some(i) => i - 1,
        };
        self.current = Some(prev);
        self.selected = prev;
        self.entries.get(prev).map(|e| e.id.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::*;
    use std::time::Duration;

    fn entry(id: &str) -> QueueEntry {
        QueueEntry {
            id: QueueEntryId(id.into()),
            track: Track {
                id: TrackId(id.into()),
                title: id.into(),
                artists: vec![],
                album: None,
                duration: Some(Duration::from_secs(60)),
                source: Source::Mock,
                kind: TrackKind::Audio,
                provider: ProviderData::Mock,
            },
        }
    }

    fn queue() -> Queue {
        Queue::new(vec![entry("a"), entry("b"), entry("c")])
    }

    #[test]
    fn selection_saturates() {
        let mut q = queue();
        q.select_up();
        assert_eq!(q.selected, 0);
        q.select_down();
        q.select_down();
        q.select_down();
        q.select_down();
        assert_eq!(q.selected, 2);
    }

    #[test]
    fn append_tracks_skips_duplicate_ids() {
        let mut q = queue();
        q.selected = 1;
        let duplicate = q.entries[0].track.clone();
        let mut extra = q.entries[0].track.clone();
        extra.id = TrackId("d".into());
        extra.title = "extra".into();

        let appended = q.append_tracks(vec![duplicate, extra], "page");

        assert_eq!(appended.len(), 1);
        assert_eq!(q.len(), 4);
        assert_eq!(q.selected, 1);
    }

    #[test]
    fn next_advances_and_stops() {
        let mut q = queue();
        assert_eq!(q.next(), Some(QueueEntryId("a".into())));
        assert_eq!(q.next(), Some(QueueEntryId("b".into())));
        assert_eq!(q.next(), Some(QueueEntryId("c".into())));
        assert_eq!(q.next(), None);
        assert_eq!(q.current, None);
    }

    #[test]
    fn previous_saturates_at_zero() {
        let mut q = queue();
        q.current = Some(2);
        assert_eq!(q.previous(), Some(QueueEntryId("b".into())));
        assert_eq!(q.previous(), Some(QueueEntryId("a".into())));
        assert_eq!(q.previous(), Some(QueueEntryId("a".into())));
    }

    #[test]
    fn empty_queue_is_safe() {
        let mut q = Queue::default();
        assert!(q.next().is_none());
        assert!(q.previous().is_none());
        assert!(q.select_current_from_selected().is_none());
        assert!(q.selected_entry().is_none());
    }
}
