# Audio visualization

The visualization displays a frequency spectrum. It is not a beat detector, BPM estimator, or measure of playback progress.

## Capture and analysis

When mpv is available on a supported Unix-like setup, the application attempts to capture PCM from mpv's PipeWire playback node. Capture is handled independently from terminal rendering. The implementation uses PipeWire command-line tools to locate mpv's output ports, start a capture stream without linking it to the default microphone, and connect only the matching mpv playback ports.

PCM samples are processed by `FftSpectrum`. The analyzer uses a Hann window and `rustfft`, groups magnitudes into logarithmically spaced bands, and smooths changes so attacks rise quickly and bars decay more gradually. The number of displayed bands is configurable within a bounded range.

Capture or tool failures are reported in the visualization area. They do not prevent playback or terminate the interface.

## Simulated fallback

If real PCM is not available, the application uses `SimulatedSpectrum`. The UI labels this output as simulated. The label changes only after real PCM has been received; a configured flag is not treated as proof of live audio analysis.

## Requirements and limitations

- Real capture depends on PipeWire, the required command-line tools (`pw-dump`, `pw-record`, and `pw-link`), and a working mpv audio node.
- Capture is tied to mpv's process identity and playback ports. It is not a general desktop loopback capture.
- The current capture implementation is platform-specific; the simulated spectrum remains available where real capture is unavailable.
- A running capture failure or lack of incoming PCM should not be interpreted as evidence that playback itself has failed.
- Spectrum values represent frequency energy from captured samples, not source metadata or musical beat positions.
