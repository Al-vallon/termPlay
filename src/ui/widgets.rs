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
    let w = area.width.saturating_sub(8).min(72);
    let h = (keys.len() as u16 + 8).min(area.height.saturating_sub(2));
    let rect = Rect::new(
        area.x + (area.width.saturating_sub(w)) / 2,
        area.y + (area.height.saturating_sub(h)) / 2,
        w,
        h,
    );

    let mut lines = vec![Line::from(Span::styled(
        "termPlay — /help",
        Style::default()
            .fg(theme.accent)
            .add_modifier(Modifier::BOLD),
    ))];
    lines.push(Line::from(""));
    for (k, v) in keys {
        lines.push(Line::from(vec![
            Span::styled(format!("{k:>12}"), Style::default().fg(theme.violet)),
            Span::raw("  "),
            Span::styled((*v).to_string(), Style::default().fg(theme.cyan)),
        ]));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "[visualizer].enabled hides the bars only. Playback and PCM analysis keep running.",
        Style::default().fg(theme.warn),
    )));
    lines.push(Line::from(Span::styled(
        "[visualizer].simulated is ignored; the label follows real PCM from mpv.",
        Style::default().fg(theme.dim),
    )));
    lines.push(Line::from(Span::styled(
        "Esc or ? closes. /help opens this list.",
        Style::default().fg(theme.dim),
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
            .gauge_style(Style::default().fg(theme.cyan).bg(theme.selected_bg))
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
        Span::raw("  "),
        Span::styled(
            if ctx.show_video {
                "[x] display video"
            } else {
                "[ ] display video"
            },
            Style::default().fg(if ctx.show_video {
                theme.violet
            } else {
                theme.dim
            }),
        ),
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
        ctx.capture_note,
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
    /// Checkbox. Off until the user presses `x`, then Enter reloads with video.
    pub show_video: bool,
    pub spectrum_bands: &'a [f32],
    /// player backend simulated (M1) vs real (M2.1 mpv)
    pub simulated: bool,
    /// spectrum data simulated (always in M1/M2.1) — labelled separately
    pub spectrum_simulated: bool,
    /// `[visualizer].enabled` — hides the bars only. PCM analysis still runs.
    pub spectrum_enabled: bool,
    /// PipeWire capture failure, or empty when there is nothing to report.
    pub capture_note: &'a str,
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
    note: &str,
) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    if !enabled {
        let inner = block("spectrum off", false, theme);
        let body = inner.inner(area);
        frame.render_widget(inner, area);
        let text = if note.is_empty() {
            "[visualizer].enabled = false hides this view only. Playback and PCM analysis keep running.".to_string()
        } else {
            format!("[visualizer].enabled = false hides this view only. Playback continues. {note}")
        };
        frame.render_widget(
            Paragraph::new(text)
                .style(Style::default().fg(theme.dim))
                .wrap(Wrap { trim: true }),
            body,
        );
        return;
    }

    let (plot, note_area) = if note.is_empty() || area.height < 2 {
        (area, None)
    } else {
        let parts = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Min(1), Constraint::Length(1)])
            .split(area);
        (parts[0], Some(parts[1]))
    };

    let title: std::borrow::Cow<'_, str> = if simulated {
        "spectrum (simulated)".into()
    } else if !note.is_empty() && note_area.is_none() {
        format!("spectrum — {note}").into()
    } else {
        "spectrum".into()
    };
    let inner = block(&title, false, theme);
    let body = inner.inner(plot);
    frame.render_widget(inner, plot);
    if let Some(note_area) = note_area {
        frame.render_widget(
            Paragraph::new(Span::styled(
                note.to_string(),
                Style::default().fg(theme.warn),
            )),
            note_area,
        );
    }

    if body.width == 0 || body.height == 0 || bands.is_empty() {
        return;
    }

    let cols = body.width as usize;
    let rows = body.height as usize;
    let violet = rgb_of(theme.violet);
    let cyan = rgb_of(theme.cyan);
    // Eighth-blocks so a small change in loudness still moves the tip of the bar.
    const STEPS: [&str; 8] = [" ", "▁", "▂", "▃", "▄", "▅", "▆", "▇"];

    let mut lines: Vec<Line> = Vec::with_capacity(rows);
    for row in 0..rows {
        let from_bottom = rows - row; // 1..=rows
        let mut spans: Vec<Span> = Vec::with_capacity(cols);
        for c in 0..cols {
            let band = bands[(c * bands.len()) / cols].clamp(0.0, 1.0);
            let height = band * rows as f32;
            let full_rows = height.floor() as usize;
            let frac = height - full_rows as f32;
            let ch = if !theme.unicode {
                if full_rows >= from_bottom { "#" } else { " " }
            } else if full_rows >= from_bottom {
                "█"
            } else if full_rows + 1 == from_bottom {
                let step = (frac * 8.0).round() as usize;
                STEPS[step.min(7)]
            } else {
                " "
            };
            let t = c as f32 / cols.max(1) as f32;
            let color = if simulated {
                mix(rgb_of(theme.bar_simulated), cyan, t)
            } else {
                mix(violet, cyan, t)
            };
            spans.push(Span::styled(ch, Style::default().fg(color)));
        }
        lines.push(Line::from(spans));
    }

    frame.render_widget(
        Paragraph::new(lines).style(Style::default().bg(theme.bg)),
        body,
    );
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

fn rgb_of(color: Color) -> (u8, u8, u8) {
    match color {
        Color::Rgb(r, g, b) => (r, g, b),
        Color::Cyan => (45, 212, 191),
        Color::Magenta => (192, 132, 252),
        _ => (192, 132, 252),
    }
}

fn mix(a: (u8, u8, u8), b: (u8, u8, u8), t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    let ch = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color::Rgb(ch(a.0, b.0), ch(a.1, b.1), ch(a.2, b.2))
}
