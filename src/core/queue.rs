//! Queue operations (pure). Queue selection is independent of what is playing.

use crate::core::model::{QueueEntry, QueueEntryId, Track, TrackId};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Queue {
    pub entries: Vec<QueueEntry>,
    pub selected: usize,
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

    pub fn append_tracks(&mut self, tracks: Vec<Track>, id_prefix: &str) -> Vec<Track> {
        let mut seen: std::collections::HashSet<TrackId> = self
            .entries
            .iter()
            .map(|entry| entry.track.id.clone())
            .collect();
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

    pub fn select_up(&mut self) {
        self.selected = self.selected.saturating_sub(1);
    }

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

    pub fn select_current_from_selected(&mut self) -> Option<QueueEntryId> {
        if self.entries.is_empty() {
            self.current = None;
            return None;
        }
        self.current = Some(self.selected);
        self.entries
            .get(self.selected)
            .map(|entry| entry.id.clone())
    }

    pub fn next(&mut self) -> Option<QueueEntryId> {
        if self.entries.is_empty() {
            self.current = None;
            return None;
        }
        let next = match self.current {
            Some(index) => index + 1,
            None => 0,
        };
        if next >= self.entries.len() {
            self.current = None;
            return None;
        }
        self.current = Some(next);
        self.selected = next;
        self.entries.get(next).map(|entry| entry.id.clone())
    }

    pub fn previous(&mut self) -> Option<QueueEntryId> {
        if self.entries.is_empty() {
            self.current = None;
            return None;
        }
        let previous = match self.current {
            Some(0) | None => 0,
            Some(index) => index - 1,
        };
        self.current = Some(previous);
        self.selected = previous;
        self.entries.get(previous).map(|entry| entry.id.clone())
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
    fn append_tracks_skips_duplicates_and_preserves_selection() {
        let mut queue = queue();
        queue.selected = 1;
        let duplicate = queue.entries[0].track.clone();
        let mut extra = duplicate.clone();
        extra.id = TrackId("d".into());
        let appended = queue.append_tracks(vec![duplicate, extra], "page");
        assert_eq!(appended.len(), 1);
        assert_eq!(queue.len(), 4);
        assert_eq!(queue.selected, 1);
    }

    #[test]
    fn selection_navigation_is_safe() {
        let mut queue = queue();
        queue.select_up();
        assert_eq!(queue.selected, 0);
        queue.select_down();
        queue.select_down();
        assert_eq!(queue.selected, 2);
        assert_eq!(queue.next(), None);
        assert_eq!(queue.previous(), Some(QueueEntryId("c".into())));
    }
}
