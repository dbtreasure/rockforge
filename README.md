# Bass Trainer

A native macOS tuner application for bass guitar, built with Rust, eframe, and egui. Designed for use with Focusrite Scarlett audio interfaces.

## Features (P0 - MVP)

- Real-time pitch detection with low latency (<300ms)
- Large, clear note display with frequency and cents offset
- Visual tuning bar with ±50¢ range
- Input level meter with dBFS display
- Device selection and hot-reload
- 48kHz sample rate for professional audio quality
- Optimized for bass frequencies (E1-G3)

## Requirements

- macOS 13+ (optimized for Apple Silicon)
- Rust 1.78+
- Audio interface (recommended: Focusrite Scarlett Solo/2i2)

## Building

### Standard build (with audio input):
```bash
cargo build --release
```

### Test mode build (with synthetic signal generator):
```bash
cargo build --release --features test-signals
```

## Running

### Normal mode:
```bash
cargo run --release
```

### Test mode (for development/testing):
```bash
cargo run --release --features test-signals
```

## Setup

1. Connect your bass to your audio interface (use Hi-Z/INST input)
2. Set your system audio input to the Scarlett interface at 48kHz
3. Run the application
4. Use the device dropdown to select your input device if needed
5. Adjust input gain on your interface for optimal signal (aim for -12 to -6 dBFS)

## Performance

- Target latency: <300ms from pluck to stable reading
- CPU usage: <10% on M-series Macs
- Accuracy: ±5¢ for sustained notes

## Technical Details

- **Pitch Detection**: Autocorrelation with parabolic interpolation
- **Window Size**: 4096 samples (~85ms @ 48kHz)
- **Hop Size**: 256 samples (~5.3ms update rate)
- **Frequency Range**: 41-400 Hz (E1-G4)
- **High-pass Filter**: 30Hz Butterworth (2nd order)
- **Noise Gate**: -60 dBFS

## Troubleshooting

### No Audio Input
- Check macOS audio permissions (System Preferences → Security & Privacy → Microphone)
- Ensure your interface is connected and recognized
- Verify 48kHz sample rate in Audio MIDI Setup

### Poor Pitch Detection
- Increase input gain on your interface
- Ensure single note playing (mute other strings)
- Check for electromagnetic interference
- Use bridge or neck pickup for clearer fundamental

## Development

### Running Tests
```bash
cargo test
```

### Test Signal Mode
Build with `--features test-signals` to enable synthetic signal generation for testing pitch detection accuracy without requiring an audio interface.

## Roadmap

- **P1**: Falling-notes mini-game for scale practice
- **P2**: Walking bass builder with chord progressions
- **P3**: Jam simulation with drum and guitar backing tracks

## License

[License information to be added]