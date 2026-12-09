# Security and reliability

termPlay uses external programs for playback, media resolution, and optional audio capture. The application keeps these integrations behind adapters and treats their failures as part of normal operation.

## Process execution

- External programs are started with `std::process::Command` and explicit arguments; inputs are not assembled into shell command strings.
- User-provided URLs are passed as arguments after `--` where the called tool supports it.
- The mpv adapter disables mpv's user configuration and implicit yt-dlp integration. yt-dlp is invoked as a separate adapter.
- Child-process output and errors are handled by the relevant adapter. yt-dlp resolution has a timeout and cancellation path; mpv IPC operations have deadlines.

These controls reduce command-injection risk; they do not make third-party binaries, provider responses, or arbitrary media URLs inherently safe.

## IPC and temporary resources

The mpv IPC endpoint is created as a private, per-process endpoint on supported platforms. The adapter removes temporary socket artifacts and attempts to stop and reap the child process during shutdown and drop cleanup. Process recovery is bounded rather than an infinite restart loop.

## Credentials and provider access

The application does not implement credential storage for YouTube. The yt-dlp adapter disables cookie use and does not attempt to bypass DRM, private access, or subscription requirements. Provider behavior and availability can change independently of termPlay.

## Failure handling

Player, source, IPC, and capture failures are surfaced through errors, events, or visible status rather than being treated as successful playback. Search and media-resolution workers can be cancelled, and results from superseded requests are ignored. As with all applications invoking host tools, cleanup and cancellation remain dependent on operating-system and process behavior.

## Terminal handling

The executable is responsible for restoring terminal state when the interface exits. Terminal setup and restoration should be covered by tests when lifecycle behavior changes.
