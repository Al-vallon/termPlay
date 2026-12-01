//! termPlay binary. Thin: terminal lifecycle + run.
//! Library logic lives in `src/lib.rs`. No unsafe.

#![forbid(unsafe_code)]

use std::io::{self, Stdout};

use crossterm::{
    cursor::{Hide, Show},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::{Terminal, backend::CrosstermBackend};

use termplay::app::{self, AppError};
use termplay::install;

fn main() -> Result<(), AppError> {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("install") {
        return install::run(&args[2..]).map_err(|e| {
            AppError::Player(termplay::core::player::PlayerError::Other(e.to_string()))
        });
    }
    install_panic_hook();

    let mut guard = TerminalGuard::new()?;
    let result = app::run(guard.terminal_mut());

    // Always restore terminal before returning, regardless of `result`.
    guard.restore();
    result
}

/// RAII guard: raw mode + alternate screen + hidden cursor; restores on
/// `restore()` and on `Drop`. Clean terminal shutdown.
struct TerminalGuard {
    terminal: Terminal<CrosstermBackend<Stdout>>,
    restored: bool,
}

impl TerminalGuard {
    fn new() -> Result<Self, AppError> {
        enable_raw_mode()?;
        let mut stdout = io::stdout();
        execute!(stdout, EnterAlternateScreen, Hide)?;
        let backend = CrosstermBackend::new(stdout);
        let mut terminal = Terminal::new(backend)?;
        terminal.clear()?;
        Ok(Self {
            terminal,
            restored: false,
        })
    }

    fn terminal_mut(&mut self) -> &mut Terminal<CrosstermBackend<Stdout>> {
        &mut self.terminal
    }

    fn restore(&mut self) {
        if self.restored {
            return;
        }
        self.restored = true;
        let _ = disable_raw_mode();
        let _ = execute!(self.terminal.backend_mut(), LeaveAlternateScreen, Show);
        let _ = self.terminal.show_cursor();
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        self.restore();
    }
}

/// Restore terminal on panic, then chain to previous hook.
fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen, Show);
        previous(info);
    }));
}
