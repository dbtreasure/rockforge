use crate::state::PitchEvent;
use std::collections::VecDeque;

const SAMPLE_RATE: f32 = 48000.0;
const WINDOW_SIZE: usize = 4096;  // Balanced for performance and accuracy
const HOP_SIZE: usize = 512;  // Increased hop size for less frequent processing
const MIN_FREQ: f32 = 41.0;
const MAX_FREQ: f32 = 400.0;
const GATE_THRESHOLD_DB: f32 = -50.0;  // Raised threshold to avoid noise
const A4_FREQ: f32 = 440.0;
const A4_MIDI: f32 = 69.0;

pub struct DspProcessor {
    window_buffer: VecDeque<f32>,
    hpf: HighPassFilter,
    autocorr_buffer: Vec<f32>,
    sample_counter: usize,
    last_midi_note: Option<i32>,
    hysteresis_counter: i32,
    smoothed_freq: f32,
    smoothed_rms: f32,
}

impl DspProcessor {
    pub fn new() -> Self {
        Self {
            window_buffer: VecDeque::with_capacity(WINDOW_SIZE),
            hpf: HighPassFilter::new(30.0, SAMPLE_RATE),
            autocorr_buffer: vec![0.0; WINDOW_SIZE],
            sample_counter: 0,
            last_midi_note: None,
            hysteresis_counter: 0,
            smoothed_freq: 0.0,
            smoothed_rms: 0.0,
        }
    }

    pub fn process_samples(&mut self, samples: &[f32]) -> Option<PitchEvent> {
        self.process_samples_with_gate(samples, GATE_THRESHOLD_DB)
    }

    pub fn process_samples_with_gate(&mut self, samples: &[f32], gate_threshold_db: f32) -> Option<PitchEvent> {
        let mut result = None;

        // Process all samples into the buffer first
        for &sample in samples {
            let filtered = self.hpf.process(sample);
            self.window_buffer.push_back(filtered);

            if self.window_buffer.len() > WINDOW_SIZE {
                self.window_buffer.pop_front();
            }
        }

        self.sample_counter += samples.len();

        // Only perform pitch detection after accumulating enough samples
        if self.sample_counter >= HOP_SIZE && self.window_buffer.len() == WINDOW_SIZE {
            self.sample_counter = 0;

            let window: Vec<f32> = self.window_buffer.iter().copied().collect();

            let rms = calculate_rms(&window);
            let rms_db = 20.0 * rms.max(1e-10).log10();

            // Faster RMS response for better meter
            if rms < self.smoothed_rms {
                // Faster decay when signal drops
                self.smoothed_rms = self.smoothed_rms * 0.7 + rms * 0.3;
            } else {
                // Instant rise when signal increases
                self.smoothed_rms = rms;
            }

            // Always return an event with RMS data for calibration/metering
            // Even if no pitch detected
            if rms_db < gate_threshold_db {
                // Return RMS-only event (no pitch)
                result = Some(PitchEvent {
                    freq_hz: 0.0,
                    midi_float: 0.0,
                    midi_note: 0,
                    cents: 0,
                    rms: self.smoothed_rms,
                    rms_db: 20.0 * self.smoothed_rms.max(1e-10).log10(),
                });
            } else if let Some(freq) = self.detect_pitch(&window) {
                // More aggressive smoothing to reduce jitter
                if self.smoothed_freq > 0.0 {
                    self.smoothed_freq = self.smoothed_freq * 0.85 + freq * 0.15;
                } else {
                    self.smoothed_freq = freq;
                }

                let midi_float = freq_to_midi(self.smoothed_freq);
                let midi_note = midi_float.round() as i32;

                let mut use_current_note = true;
                if let Some(last_note) = self.last_midi_note {
                    if (midi_note - last_note).abs() > 0 {
                        self.hysteresis_counter += 1;
                        // Require more consecutive frames for note change
                        if self.hysteresis_counter < 5 {
                            use_current_note = false;
                        }
                    } else {
                        self.hysteresis_counter = 0;
                    }
                }

                if use_current_note {
                    self.last_midi_note = Some(midi_note);
                    self.hysteresis_counter = 0;

                    let cents = ((midi_float - midi_note as f32) * 100.0) as i16;

                    result = Some(PitchEvent {
                        freq_hz: self.smoothed_freq,
                        midi_float,
                        midi_note,
                        cents,
                        rms: self.smoothed_rms,
                        rms_db: 20.0 * self.smoothed_rms.max(1e-10).log10(),
                    });
                }
            }
        }

        result
    }

    fn detect_pitch(&mut self, window: &[f32]) -> Option<f32> {
        autocorrelation(window, &mut self.autocorr_buffer);

        let min_lag = (SAMPLE_RATE / MAX_FREQ) as usize;
        let max_lag = (SAMPLE_RATE / MIN_FREQ) as usize;

        let (mut best_lag, mut best_corr) = (0, 0.0);

        for lag in min_lag..max_lag.min(WINDOW_SIZE / 2) {
            let corr = self.autocorr_buffer[lag];
            if corr > best_corr {
                best_corr = corr;
                best_lag = lag;
            }
        }

        if best_corr < 0.4 {  // Slightly lower threshold for bass frequencies
            return None;
        }

        let refined_lag = if best_lag > 0 && best_lag < self.autocorr_buffer.len() - 1 {
            parabolic_interpolation(
                best_lag,
                self.autocorr_buffer[best_lag - 1],
                self.autocorr_buffer[best_lag],
                self.autocorr_buffer[best_lag + 1],
            )
        } else {
            best_lag as f32
        };

        Some(SAMPLE_RATE / refined_lag)
    }
}

struct HighPassFilter {
    a0: f32,
    a1: f32,
    a2: f32,
    b1: f32,
    b2: f32,
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
}

impl HighPassFilter {
    fn new(cutoff: f32, sample_rate: f32) -> Self {
        let w = 2.0 * std::f32::consts::PI * cutoff / sample_rate;
        let cos_w = w.cos();
        let sin_w = w.sin();
        let alpha = sin_w / std::f32::consts::SQRT_2;

        let b0 = (1.0 + cos_w) / 2.0;
        let b1 = -(1.0 + cos_w);
        let b2 = (1.0 + cos_w) / 2.0;
        let a0 = 1.0 + alpha;
        let a1 = -2.0 * cos_w;
        let a2 = 1.0 - alpha;

        Self {
            a0: b0 / a0,
            a1: b1 / a0,
            a2: b2 / a0,
            b1: a1 / a0,
            b2: a2 / a0,
            x1: 0.0,
            x2: 0.0,
            y1: 0.0,
            y2: 0.0,
        }
    }

    fn process(&mut self, input: f32) -> f32 {
        let output = self.a0 * input + self.a1 * self.x1 + self.a2 * self.x2
            - self.b1 * self.y1 - self.b2 * self.y2;

        self.x2 = self.x1;
        self.x1 = input;
        self.y2 = self.y1;
        self.y1 = output;

        output
    }
}

fn autocorrelation(signal: &[f32], output: &mut [f32]) {
    let n = signal.len();
    output.fill(0.0);

    // Only compute for lags we actually need (skip very small lags)
    let min_lag = (SAMPLE_RATE / MAX_FREQ) as usize;
    let max_lag = ((SAMPLE_RATE / MIN_FREQ) as usize).min(n / 2);

    for lag in min_lag..=max_lag {
        if lag >= n { break; }

        let mut sum = 0.0;
        let mut norm1 = 0.0;
        let mut norm2 = 0.0;

        for i in 0..(n - lag) {
            let a = signal[i];
            let b = signal[i + lag];
            sum += a * b;
            norm1 += a * a;
            norm2 += b * b;
        }

        let norm = (norm1 * norm2).sqrt();
        output[lag] = if norm > 0.0 { sum / norm } else { 0.0 };
    }
}

fn parabolic_interpolation(peak_index: usize, y_prev: f32, y_peak: f32, y_next: f32) -> f32 {
    let x0 = (y_next - y_prev) / (2.0 * (2.0 * y_peak - y_prev - y_next));
    peak_index as f32 + x0
}

fn calculate_rms(samples: &[f32]) -> f32 {
    let sum: f32 = samples.iter().map(|x| x * x).sum();
    (sum / samples.len() as f32).sqrt()
}

fn freq_to_midi(freq: f32) -> f32 {
    A4_MIDI + 12.0 * (freq / A4_FREQ).log2()
}

pub fn midi_to_note_name(midi_note: i32) -> String {
    let note_names = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    let octave = (midi_note / 12) - 1;
    let note_index = (midi_note % 12) as usize;
    format!("{}{}", note_names[note_index], octave)
}