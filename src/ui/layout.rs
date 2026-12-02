//! Responsive layout. Conceptual zones, **not** fixed dimensions.
//! Reorganizes panels when space is insufficient; degrades to `TooSmall`.

use ratatui::layout::{Constraint, Direction, Layout, Rect};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutKind {
    /// left + center + right + bottom
    Full,
    /// center + right + bottom (left nav hidden)
    TwoPane,
    /// single pane + minimal bottom
    Single,
    /// not enough space; show message, no panic
    TooSmall,
}

/// Breakpoints. Tunable; not fixed panel sizes.
pub const MIN_WIDTH_FULL: u16 = 100;
pub const MIN_WIDTH_TWO_PANE: u16 = 64;
pub const MIN_WIDTH_SINGLE: u16 = 32;
pub const MIN_HEIGHT: u16 = 10;
pub const MIN_HEIGHT_TINY: u16 = 6;

pub fn for_size(area: Rect) -> LayoutKind {
    let w = area.width;
    let h = area.height;
    if h < MIN_HEIGHT_TINY || w < 16 {
        LayoutKind::TooSmall
    } else if w >= MIN_WIDTH_FULL && h >= MIN_HEIGHT {
        LayoutKind::Full
    } else if w >= MIN_WIDTH_TWO_PANE && h >= MIN_HEIGHT {
        LayoutKind::TwoPane
    } else if w >= MIN_WIDTH_SINGLE {
        LayoutKind::Single
    } else {
        LayoutKind::TooSmall
    }
}

pub struct Regions {
    pub left: Option<Rect>,
    pub center: Rect,
    pub right: Option<Rect>,
    pub bottom: Rect,
}

/// Split content + bottom bar. Returns per-pane regions.
pub fn regions(area: Rect, kind: LayoutKind) -> Regions {
    let bottom_height: u16 = match kind {
        LayoutKind::TooSmall => 0,
        LayoutKind::Single => 6.min(area.height.saturating_sub(4)).max(4),
        _ => {
            let room = area.height.saturating_sub(8);
            room.clamp(6, 14)
        }
    };

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(3), Constraint::Length(bottom_height)])
        .split(area);

    let content = rows[0];
    let bottom = rows[1];

    match kind {
        LayoutKind::Full => {
            let cols = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([
                    Constraint::Percentage(18),
                    Constraint::Percentage(52),
                    Constraint::Percentage(30),
                ])
                .split(content);
            Regions {
                left: Some(cols[0]),
                center: cols[1],
                right: Some(cols[2]),
                bottom,
            }
        }
        LayoutKind::TwoPane => {
            let cols = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Percentage(45), Constraint::Percentage(55)])
                .split(content);
            Regions {
                left: None,
                center: cols[0],
                right: Some(cols[1]),
                bottom,
            }
        }
        LayoutKind::Single => Regions {
            left: None,
            center: content,
            right: None,
            bottom,
        },
        LayoutKind::TooSmall => Regions {
            left: None,
            center: area,
            right: None,
            bottom: Rect::default(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(w: u16, h: u16) -> Rect {
        Rect::new(0, 0, w, h)
    }

    #[test]
    fn breakpoints() {
        assert_eq!(for_size(r(120, 40)), LayoutKind::Full);
        assert_eq!(for_size(r(80, 24)), LayoutKind::TwoPane);
        assert_eq!(for_size(r(40, 20)), LayoutKind::Single);
        assert_eq!(for_size(r(10, 4)), LayoutKind::TooSmall);
        assert_eq!(for_size(r(120, 5)), LayoutKind::TooSmall);
    }

    #[test]
    fn full_has_three_panes() {
        let reg = regions(r(120, 40), LayoutKind::Full);
        assert!(reg.left.is_some());
        assert!(reg.right.is_some());
    }
}
