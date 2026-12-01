//! Presentational helpers. Pure rendering; no state mutation.

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Clear, Gauge, List, ListItem, ListState, Paragraph, Wrap,
};

use crate::core::state::Focus;
use crate::ui::theme::Theme;

pub fn block(title: &str, focused: bool, theme: &Theme) -> Block<'static> {
    let border = if focused {
        theme.border_focus
    } else {
        theme.border
    };
    Block::default()
        .borders(Borders::ALL)
        .border_type(if theme.unicode {
            BorderType::Rounded
        } else {
            BorderType::Plain
        })
        .border_style(Style::default().fg(border))
        .title(Span::styled(
            title.to_string(),
            Style::default()
                .fg(if focused { theme.accent } else { theme.dim })
                .add_modifier(Modifier::BOLD),
        ))
        .style(Style::default().fg(theme.fg).bg(theme.bg))
}

pub fn focused(focus: Focus, which: Focus) -> bool {
    focus == which
}

/// Centered help overlay (cleared background).
pub fn help_overlay(frame: &mut Frame, area: Rect, theme: &Theme, keys: &[(&str, &str)]) {
    let w = area.width.saturating_sub(8).min(60);
    let h = (keys.len() as u16 + 4).min(area.height.saturating_sub(2));
    let rect = Rect::new(
        area.x + (area.width.saturating_sub(w)) / 2,
        area.y + (area.height.saturating_sub(h)) / 2,
        w,
        h,
    );

    let mut lines = vec![Line::from(Span::styled(
        "termPlay — keyboard (Vim + arrows)",
        Style::default()
            .fg(theme.accent)
            .add_modifier(Modifier::BOLD),
    ))];
    lines.push(Line::from(""));
    for (k, v) in keys {
        lines.push(Line::from(vec![
            Span::styled(format!("{k:>10}"), Style::default().fg(theme.accent)),
            Span::raw("  "),
            Span::styled((*v).to_string(), Style::default().fg(theme.fg)),
        ]));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Milestone 1: SIMULATED playback & spectrum. Esc/?/q close.",
        Style::default().fg(theme.warn),
    )));

    frame.render_widget(Clear, rect);
    frame.render_widget(
        Paragraph::new(lines)
            .block(block("help", true, theme))
            .alignment(Alignment::Left)
            .wrap(Wrap { trim: true }),
        rect,
    );
}

/// Bottom player bar: status + progress + volume + simulated spectrum.
pub fn bottom_bar(frame: &mut Frame, area: Rect, theme: &Theme, ctx: &BottomCtx<'_>) {
    if area.height == 0 {
        return;
    }

    let parts = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // status line
            Constraint::Length(1), // progress
            Constraint::Length(1), // info: volume + status + simulated tag
            Constraint::Min(1),    // spectrum
        ])
        .split(area);

    // status
    frame.render_widget(
        Paragraph::new(Span::styled(
            ctx.status.to_string(),
            Style::default().fg(theme.dim),
        )),
        parts[0],
    );

    // progress gauge
    let ratio = ctx.progress.clamp(0.0, 1.0);
    let label = format!("{} / {}", fmt_dur(ctx.position), fmt_dur_opt(ctx.duration));
    frame.render_widget(
        Gauge::default()
            .block(Block::default())
            .gauge_style(Style::default().fg(theme.accent).bg(Color::Reset))
            .ratio(ratio)
            .label(Span::styled(label, Style::default().fg(theme.fg))),
        parts[1],
    );

    // info line
    let status_color = match ctx.playback_status {
        crate::core::player::PlaybackStatus::Playing => theme.ok,
        crate::core::player::PlaybackStatus::Paused => theme.warn,
        crate::core::player::PlaybackStatus::Error => theme.error,
        _ => theme.dim,
    };
    let info = Line::from(vec![
        Span::styled(
            format!("vol {:>3}%", ctx.volume),
            Style::default().fg(theme.fg),
        ),
        Span::raw("  "),
        Span::styled(
            ctx.playback_label.to_string(),
            Style::default().fg(status_color),
        ),
        Span::raw("  "),
        Span::styled(
            if ctx.simulated {
                "[SIMULATED]"
            } else {
                "[REAL]"
            },
            Style::default().fg(theme.warn).add_modifier(Modifier::BOLD),
        ),
        Span::raw("  "),
        Span::styled(ctx.title.to_string(), Style::default().fg(theme.dim)),
    ]);
    frame.render_widget(Paragraph::new(info), parts[2]);

    // spectrum (always independent; labelled simulated if so; [visualizer].enabled)
    spectrum(
        frame,
        parts[3],
        theme,
        ctx.spectrum_bands,
        ctx.spectrum_enabled,
        ctx.spectrum_simulated,
    );
}

pub struct BottomCtx<'a> {
    pub status: &'a str,
    pub title: &'a str,
    pub playback_label: &'a str,
    pub playback_status: crate::core::player::PlaybackStatus,
    pub progress: f64,
    pub position: std::time::Duration,
    pub duration: Option<std::time::Duration>,
    pub volume: u8,
    pub spectrum_bands: &'a [f32],
    /// player backend simulated (M1) vs real (M2.1 mpv)
    pub simulated: bool,
    /// spectrum data simulated (always in M1/M2.1) — labelled separately
    pub spectrum_simulated: bool,
    /// `[visualizer].enabled`
    pub spectrum_enabled: bool,
}

/// Real-frequency-shaped vertical bars in M1; **simulated data**, labelled.
/// (Not beat detection. Independent of playback + rendering.) ASCII fallback.
pub fn spectrum(
    frame: &mut Frame,
    area: Rect,
    theme: &Theme,
    bands: &[f32],
    enabled: bool,
    simulated: bool,
) {
    if !enabled || area.width == 0 || area.height == 0 {
        return;
    }

    let title = if simulated {
        "spectrum (simulated)"
    } else {
        "spectrum"
    };
    let inner = block(title, false, theme);
    let body = inner.inner(area);
    frame.render_widget(inner, area);

    if body.width == 0 || body.height == 0 || bands.is_empty() {
        return;
    }

    let cols = body.width as usize;
    let rows = body.height as usize;
    let color = if simulated {
        theme.bar_simulated
    } else {
        theme.bar
    };
    let full = if theme.unicode { "\u{2588}" } else { "#" };
    let empty = " ";

    // resample bands to `cols`
    let mut lines: Vec<Line> = Vec::with_capacity(rows);
    for row in 0..rows {
        let from_bottom = rows - row; // 1..=rows
        let mut spans: Vec<Span> = Vec::with_capacity(cols);
        for c in 0..cols {
            let band = bands[(c * bands.len()) / cols].clamp(0.0, 1.0);
            let filled_cells = (band * rows as f32).round() as usize;
            let ch = if filled_cells >= from_bottom {
                full
            } else {
                empty
            };
            spans.push(Span::styled(ch, Style::default().fg(color)));
        }
        lines.push(Line::from(spans));
    }

    frame.render_widget(Paragraph::new(lines), body);
}

pub fn list_widget<'a>(
    title: &str,
    items: Vec<ListItem<'a>>,
    focused: bool,
    theme: &Theme,
) -> List<'a> {
    List::new(items)
        .block(block(title, focused, theme))
        .style(Style::default().fg(theme.fg).bg(theme.bg))
        .highlight_style(
            Style::default()
                .fg(theme.selected_fg)
                .bg(theme.selected_bg)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol(if theme.unicode { "▶ " } else { "> " })
}

pub fn render_list(frame: &mut Frame, area: Rect, list: List, state: &mut ListState) {
    frame.render_stateful_widget(list, area, state);
}

pub fn fmt_dur(d: std::time::Duration) -> String {
    let s = d.as_secs();
    format!("{:02}:{:02}", s / 60, s % 60)
}

pub fn fmt_dur_opt(d: Option<std::time::Duration>) -> String {
    d.map(fmt_dur).unwrap_or_else(|| "--:--".into())
}
