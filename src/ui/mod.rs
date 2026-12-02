//! UI layer. **Rendering is separate from state transitions.** `render` takes
//! `&AppState`, never mutates. Ratatui only; core has no terminal types.
//! Adaptive responsive layout + centralized theme + capability fallbacks.

pub mod layout;
pub mod theme;
pub mod widgets;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{ListItem, ListState, Paragraph};

use crate::core::state::{AppState, Focus, UiMode};
use crate::input::keymap::DEFAULT_KEYS;
use crate::ui::layout::{LayoutKind, for_size, regions};
use crate::ui::theme::{Theme, ThemeEnv};
use crate::ui::widgets::{
    BottomCtx, block, bottom_bar, focused, help_overlay, list_widget, render_list,
};

pub fn render(frame: &mut Frame, state: &AppState) {
    let area = frame.area();
    let mut env = ThemeEnv::from_env();
    env.no_color = env.no_color || state.no_color; // NO_COLOR + config
    env.unicode = env.unicode && state.unicode;
    let theme = Theme::resolve(state.theme_kind, &env);

    // clear background style
    let base = Paragraph::new("").style(Style::default().fg(theme.fg).bg(theme.bg));
    frame.render_widget(base, area);

    let kind = for_size(area);
    let reg = regions(area, kind);

    if kind == LayoutKind::TooSmall {
        let msg = Paragraph::new(Line::from(Span::styled(
            "terminal too small",
            Style::default().fg(theme.warn).add_modifier(Modifier::BOLD),
        )))
        .style(Style::default().fg(theme.fg).bg(theme.bg));
        frame.render_widget(msg, area);
    } else {
        render_left(frame, reg.left, state, &theme);
        render_center(frame, reg.center, state, &theme, kind);
        render_right(frame, reg.right, state, &theme);
        render_bottom(frame, reg.bottom, state, &theme, kind);
    }

    if state.mode == UiMode::Help {
        help_overlay(frame, area, &theme, DEFAULT_KEYS);
    }
}

fn render_left(frame: &mut Frame, area: Option<Rect>, state: &AppState, theme: &Theme) {
    let Some(area) = area else { return };
    let items = vec![
        ListItem::new(Line::from(Span::styled(
            "• mock",
            Style::default().fg(theme.cyan),
        ))),
        ListItem::new(Line::from(Span::styled(
            "• (local later)",
            Style::default().fg(theme.dim),
        ))),
        ListItem::new(Line::from(Span::styled(
            "• (youtube later)",
            Style::default().fg(theme.violet),
        ))),
        ListItem::new(Line::from(Span::styled(
            "• (radio later)",
            Style::default().fg(theme.dim),
        ))),
    ];
    let list = list_widget("sources", items, focused(state.focus, Focus::Left), theme);
    let mut st = ListState::default().with_selected(Some(0));
    render_list(frame, area, list, &mut st);
}

fn render_center(frame: &mut Frame, area: Rect, state: &AppState, theme: &Theme, kind: LayoutKind) {
    let title = match kind {
        LayoutKind::Single => "library",
        _ => "search / results / library",
    };

    // inner split: search bar + list
    let inner_area = block(title, focused(state.focus, Focus::Center), theme).inner(area);
    frame.render_widget(
        block(title, focused(state.focus, Focus::Center), theme),
        area,
    );

    let chunks = ratatui::layout::Layout::default()
        .direction(ratatui::layout::Direction::Vertical)
        .constraints([
            ratatui::layout::Constraint::Length(1),
            ratatui::layout::Constraint::Min(1),
        ])
        .split(inner_area);

    // search line
    let search = if state.mode == UiMode::Search {
        format!("/{}", state.search_query)
    } else if state.mode == UiMode::Normal && !state.results_query.is_empty() {
        format!("results for '{}'", state.results_query)
    } else if state.mode == UiMode::Normal {
        "press / to search, /help for commands".to_string()
    } else {
        String::new()
    };
    frame.render_widget(
        Paragraph::new(Span::styled(search, Style::default().fg(theme.violet))),
        chunks[0],
    );

    // library list (mock tracks). NOTE: search filtering is not implemented in M1.
    let items: Vec<ListItem> = state
        .library
        .iter()
        .map(|t| {
            ListItem::new(Line::from(vec![
                Span::styled(t.title.clone(), Style::default().fg(theme.accent)),
                Span::raw("  "),
                Span::styled(t.artist_line(), Style::default().fg(theme.cyan)),
            ]))
        })
        .collect();

    // reflect queue selection index for the center list when focused
    let selected = if state.queue.selected < state.library.len() {
        Some(state.queue.selected)
    } else {
        None
    };

    let list = list_widget("", items, focused(state.focus, Focus::Center), theme);
    let mut st = ListState::default().with_selected(selected);
    render_list(frame, chunks[1], list, &mut st);
}

fn render_right(frame: &mut Frame, area: Option<Rect>, state: &AppState, theme: &Theme) {
    let Some(area) = area else { return };

    let current_idx = state.queue.current;
    let selected = state.queue.selected;

    let items: Vec<ListItem> = state
        .queue
        .entries
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let marker = if Some(i) == current_idx { "▶" } else { " " };
            let marker = if !theme.unicode && Some(i) == current_idx {
                ">"
            } else {
                marker
            };
            ListItem::new(Line::from(vec![
                Span::styled(format!("{marker} "), Style::default().fg(theme.ok)),
                Span::styled(e.track.title.clone(), Style::default().fg(theme.accent)),
                Span::raw("  "),
                Span::styled(
                    widgets::fmt_dur_opt(e.track.duration),
                    Style::default().fg(theme.cyan),
                ),
            ]))
        })
        .collect();

    let title = format!("queue ({})", state.queue.len());
    let list = list_widget(&title, items, focused(state.focus, Focus::Right), theme);
    let mut st = ListState::default().with_selected(Some(selected));
    render_list(frame, area, list, &mut st);
}

fn render_bottom(frame: &mut Frame, area: Rect, state: &AppState, theme: &Theme, kind: LayoutKind) {
    let title = state
        .playback
        .current
        .as_ref()
        .and_then(|id| {
            state
                .queue
                .entries
                .iter()
                .find(|e| &e.id == id)
                .map(|e| e.track.title.clone())
        })
        .unwrap_or_else(|| "nothing playing".to_string());

    let playback_label = match state.playback.status {
        crate::core::player::PlaybackStatus::Stopped => "stopped",
        crate::core::player::PlaybackStatus::Loading => "loading",
        crate::core::player::PlaybackStatus::Playing => "playing",
        crate::core::player::PlaybackStatus::Paused => "paused",
        crate::core::player::PlaybackStatus::Buffering => "buffering",
        crate::core::player::PlaybackStatus::Ended => "ended",
        crate::core::player::PlaybackStatus::Error => "error",
    };

    let _ = kind;
    bottom_bar(
        frame,
        area,
        theme,
        &BottomCtx {
            status: &state.status_line,
            title: &title,
            playback_label,
            playback_status: state.playback.status,
            progress: state.playback.progress(),
            position: state.playback.position,
            duration: state.playback.duration,
            volume: state.volume.percent(),
            spectrum_bands: &state.spectrum.bands,
            simulated: state.simulated,
            spectrum_simulated: state.spectrum.simulated,
            spectrum_enabled: state.visualizer_enabled,
            capture_note: &state.capture_note,
        },
    );
}
