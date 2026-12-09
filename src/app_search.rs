//! Search pagination state shared by the terminal application loop.

use std::time::{Duration, Instant};

pub const YOUTUBE_PAGE_SIZE: usize = 50;
pub const YOUTUBE_PREFETCH: usize = 8;

#[derive(Debug, Clone)]
pub struct SearchPager {
    pub query: String,
    pub loaded: usize,
    pub loading: bool,
    pub exhausted: bool,
    pub failures: u8,
    pub retry_at: Instant,
}

impl Default for SearchPager {
    fn default() -> Self {
        Self {
            query: String::new(),
            loaded: 0,
            loading: false,
            exhausted: true,
            failures: 0,
            retry_at: Instant::now(),
        }
    }
}

impl SearchPager {
    pub fn start(&mut self, query: String) {
        *self = Self {
            query,
            loaded: 0,
            loading: true,
            exhausted: false,
            failures: 0,
            retry_at: Instant::now(),
        };
    }

    pub fn first_page_applied(&mut self, count: usize) {
        self.loading = false;
        self.loaded = count;
        self.exhausted = count < YOUTUBE_PAGE_SIZE;
        self.failures = 0;
    }

    pub fn page_applied(&mut self, count: usize, hard_cap: usize) {
        self.loading = false;
        self.failures = 0;
        self.loaded = self.loaded.saturating_add(count);
        self.exhausted = count < YOUTUBE_PAGE_SIZE || self.loaded >= hard_cap;
    }

    /// Returns true once retries are exhausted.
    pub fn page_failed(&mut self) -> bool {
        self.loading = false;
        self.failures = self.failures.saturating_add(1);
        let exhausted = self.failures >= 3;
        self.exhausted = exhausted;
        self.retry_at = if exhausted {
            Instant::now()
        } else {
            Instant::now() + Duration::from_secs(3)
        };
        exhausted
    }

    pub fn can_load_more(&self, now: Instant) -> bool {
        !self.loading && !self.exhausted && now >= self.retry_at && !self.query.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_first_page_marks_search_exhausted() {
        let mut pager = SearchPager::default();
        pager.start("jazz".into());
        pager.first_page_applied(10);
        assert_eq!(pager.loaded, 10);
        assert!(pager.exhausted);
        assert!(!pager.loading);
    }

    #[test]
    fn pager_allows_two_retries_then_exhausts() {
        let mut pager = SearchPager::default();
        pager.start("jazz".into());
        assert!(!pager.page_failed());
        assert!(!pager.page_failed());
        assert!(pager.page_failed());
        assert!(pager.exhausted);
    }
}
