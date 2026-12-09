//! UI layer.

pub mod layout;
pub mod theme;
pub mod widgets;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, ListItem, ListState, Paragraph, Wrap};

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
    env.no_color = env.no_color || state.no_color;
    env.unicode = env.unicode && state.unicode;
    let theme = Theme::resolve(state.theme_kind, &env);
    let base = Paragraph::new("").style(Style::default().fg(theme.fg).bg(theme.bg));
    frame.render_widget(base, area);

    let kind = for_size(area);
    let reg = regions(area, kind);
    if kind == LayoutKind::TooSmall {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                "terminal too small",
                Style::default().fg(theme.warn).add_modifier(Modifier::BOLD),
            ))),
            area,
        );
    } else {
        render_left(frame, reg.left, state, &theme);
        render_center(frame, reg.center, state, &theme, kind);
        render_right(frame, reg.right, state, &theme);
        render_bottom(frame, reg.bottom, state, &theme, kind);
    }

    if state.mode == UiMode::Help {
        help_overlay(frame, area, &theme, DEFAULT_KEYS);
    }
    if state.mode == UiMode::Errors {
        errors_overlay(frame, area, state, &theme);
    }
}

fn errors_overlay(frame: &mut Frame, area: Rect, state: &AppState, theme: &Theme) {
    let w = area.width.saturating_sub(8).min(80).max(24);
    let h = area.height.saturating_sub(4).min(18).max(5);
    let rect = Rect::new(
        area.x + (area.width.saturating_sub(w)) / 2,
        area.y + (area.height.saturating_sub(h)) / 2,
        w,
        h,
    );

    let mut lines = vec![Line::from(Span::styled(
        "Session errors",
        Style::default()
            .fg(theme.accent)
            .add_modifier(Modifier::BOLD),
    ))];
    if state.errors.is_empty() {
        lines.push(Line::from(Span::styled(
            "No errors in this session.",
            Style::default().fg(theme.dim),
        )));
    } else {
        for (i, error) in state.errors.iter().enumerate() {
            let style = if i == state.error_selected {
                Style::default()
                    .fg(theme.selected_fg)
                    .bg(theme.selected_bg)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(theme.error)
            };
            lines.push(Line::from(Span::styled(
                format!("{} {}", i + 1, error.message),
                style,
            )));
        }
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "j/k: navigate   c: clear   Esc/e: close",
        Style::default().fg(theme.dim),
    )));

    frame.render_widget(Clear, rect);
    frame.render_widget(
        Paragraph::new(lines)
            .block(block("errors", true, theme))
            .wrap(Wrap { trim: true }),
        rect,
    );
}

fn render_left(frame: &mut Frame, area: Option<Rect>, state: &AppState, theme: &Theme) {
    let Some(area) = area else { return };
    use crate::core::state::LibraryOrigin;
    let youtube = if state.youtube_ready {
        "scroll for more"
    } else {
        "yt-dlp missing"
    };
    let local = if state.local_count > 0 {
        format!("{} files", state.local_count)
    } else {
        "no folder".into()
    };
    let rows = [
        ("YouTube", youtube.to_string(), Some(LibraryOrigin::YouTube)),
        (
            "Playlist",
            "paste URL".into(),
            Some(LibraryOrigin::Playlist),
        ),
        ("Local", local, Some(LibraryOrigin::Local)),
        ("Radio", "not connected".into(), None),
    ];
    let selected = rows
        .iter()
        .position(|(_, _, origin)| *origin == Some(state.origin));
    let items: Vec<ListItem> = rows
        .into_iter()
        .map(|(name, detail, origin)| {
            let on = origin == Some(state.origin);
            ListItem::new(vec![
                Line::from(Span::styled(
                    name,
                    Style::default().fg(if on { theme.accent } else { theme.fg }),
                )),
                Line::from(Span::styled(
                    format!("  {detail}"),
                    Style::default().fg(if on { theme.cyan } else { theme.dim }),
                )),
            ])
        })
        .collect();
    let list = list_widget("sources", items, focused(state.focus, Focus::Left), theme);
    let mut st = ListState::default().with_selected(selected);
    render_list(frame, area, list, &mut st);
}

fn render_center(
    frame: &mut Frame,
    area: Rect,
    state: &AppState,
    theme: &Theme,
    _kind: LayoutKind,
) {
    let title = match state.origin {
        crate::core::state::LibraryOrigin::YouTube => "youtube",
        crate::core::state::LibraryOrigin::Playlist => "playlist",
        crate::core::state::LibraryOrigin::Local => "local",
        crate::core::state::LibraryOrigin::Samples => "samples",
    };
    let inner = block(title, focused(state.focus, Focus::Center), theme).inner(area);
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
        .split(inner);
    let search = if state.mode == UiMode::Search {
        format!("/{}", state.search_query)
    } else if state.mode == UiMode::Normal && !state.results_query.is_empty() {
        format!("results for '{}'", state.results_query)
    } else if state.mode == UiMode::Normal {
        "press / to search, scroll for more, or paste a playlist URL".to_string()
    } else {
        String::new()
    };
    frame.render_widget(
        Paragraph::new(Span::styled(search, Style::default().fg(theme.violet))),
        chunks[0],
    );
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
    let items: Vec<ListItem> = state
        .queue
        .entries
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let marker = if Some(i) == state.queue.current {
                if theme.unicode { "▶" } else { ">" }
            } else {
                " "
            };
            ListItem::new(Line::from(vec![
                Span::styled(format!("{marker} "), Style::default().fg(theme.ok)),
                Span::styled(e.track.title.clone(), Style::default().fg(theme.accent)),
                Span::raw("  "),
                Span::styled(
                    crate::ui::widgets::fmt_dur_opt(e.track.duration),
                    Style::default().fg(theme.cyan),
                ),
            ]))
        })
        .collect();
    let title = format!("queue ({})", state.queue.len());
    let list = list_widget(&title, items, focused(state.focus, Focus::Right), theme);
    let mut st = ListState::default().with_selected(Some(state.queue.selected));
    render_list(frame, area, list, &mut st);
}

fn render_bottom(
    frame: &mut Frame,
    area: Rect,
    state: &AppState,
    theme: &Theme,
    _kind: LayoutKind,
) {
    let title = state
        .playback
        .current
        .as_ref()
        .and_then(|id| state.queue.entries.iter().find(|e| &e.id == id))
        .map(|e| e.track.title.clone())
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
            show_video: state.display_video,
            spectrum_bands: &state.spectrum.bands,
            simulated: state.simulated,
            spectrum_simulated: state.spectrum.simulated,
            spectrum_enabled: state.visualizer_enabled,
            capture_note: &state.capture_note,
        },
    );
}
