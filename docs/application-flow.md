# Application flow

The application separates terminal input, user intent, state transitions, side effects, and rendering. This keeps the core deterministic and makes playback integrations replaceable.

## Event and effect model

1. Crossterm reports a key or terminal resize.
2. `input` converts the terminal event into a terminal-independent `InputEvent` and maps keys to a `Command` using the active keymap and UI mode.
3. The application wraps the command in an `AppEvent` and passes it to `core::update`.
4. `update` changes `AppState` and returns `Effects`. Playback work is expressed as `PlayerCommand` values; the reducer does not perform I/O.
5. The application applies those commands to the selected `Player` implementation.
6. Playback events are drained without blocking, wrapped as `AppEvent::Playback`, and passed back through `update`.
7. The UI renders the current state. Rendering does not change application state.

```mermaid
sequenceDiagram
    participant T as Terminal / Crossterm
    participant I as input
    participant A as app loop
    participant C as core::update
    participant P as Player
    participant U as ui

    T->>I: key or resize
    I->>A: InputEvent / Command
    A->>C: AppEvent
    C->>C: update AppState
    C-->>A: Effects / PlayerCommand
    A->>P: apply command
    P-->>A: PlayerEvent (channel)
    A->>C: AppEvent::Playback
    C->>C: update AppState
    A->>U: render(&AppState)
```

## Event-loop behavior

The loop polls terminal events with a short timeout, advances the simulated player and spectrum where applicable, drains player and worker channels, applies completed search or resolution results, then renders. The mpv implementation communicates over channels and does not make the UI wait for ordinary playback commands.

External work is generation-tagged. When a later search or load supersedes an earlier request, cancellation is signalled and results from stale generations are ignored.

## State and rendering

`AppState` has one owner: the application loop. The reducer receives `&mut AppState`; the renderer receives `&AppState`. This avoids shared mutable application state and makes transitions testable without a terminal or mpv process.

Resize events update the available dimensions. The UI selects a layout based on the current terminal size and degrades to a small-window message instead of relying on fixed panel dimensions.

## Shutdown

Quitting sets the application's shutdown state and emits a player shutdown command. Before returning, the application cancels active search and load work and shuts down the player adapter. Terminal mode restoration is managed by the executable's terminal lifecycle code.
