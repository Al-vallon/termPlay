//! Input adapter: crossterm → raw [`InputEvent`] → [`Command`].
//! Raw events and intents are separated; core never sees crossterm types.

pub mod keymap;

pub use keymap::{Keymap, map_key};

use crossterm::event::{Event, KeyEventKind};

use crate::core::event::{InputEvent, KeyCode as CoreKeyCode, KeyInput, Modifiers};

/// Convert a crossterm `Event` into a raw [`InputEvent`] (if relevant).
/// Key *release* events are ignored. Resize is passed through.
pub fn to_input_event(event: &Event) -> Option<InputEvent> {
    match event {
        Event::Key(k) => {
            if k.kind != KeyEventKind::Press {
                return None;
            }
            Some(InputEvent::Key(KeyInput {
                code: map_key_code(k.code),
                modifiers: Modifiers {
                    ctrl: k
                        .modifiers
                        .contains(crossterm::event::KeyModifiers::CONTROL),
                    alt: k.modifiers.contains(crossterm::event::KeyModifiers::ALT),
                    shift: k.modifiers.contains(crossterm::event::KeyModifiers::SHIFT),
                },
            }))
        }
        Event::Resize(w, h) => Some(InputEvent::Resize {
            width: *w,
            height: *h,
        }),
        _ => None,
    }
}

fn map_key_code(code: crossterm::event::KeyCode) -> CoreKeyCode {
    use crossterm::event::KeyCode as K;
    match code {
        K::Char(c) => CoreKeyCode::Char(c),
        K::Enter => CoreKeyCode::Enter,
        K::Esc => CoreKeyCode::Esc,
        K::Backspace => CoreKeyCode::Backspace,
        K::Tab => CoreKeyCode::Tab,
        K::BackTab => CoreKeyCode::BackTab,
        K::Up => CoreKeyCode::Up,
        K::Down => CoreKeyCode::Down,
        K::Left => CoreKeyCode::Left,
        K::Right => CoreKeyCode::Right,
        K::Home => CoreKeyCode::Home,
        K::End => CoreKeyCode::End,
        K::PageUp => CoreKeyCode::PageUp,
        K::PageDown => CoreKeyCode::PageDown,
        K::F(n) => CoreKeyCode::F(n),
        _ => CoreKeyCode::Unknown,
    }
}
