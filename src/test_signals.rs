use std::f32::consts::PI;

pub struct TestSignalGenerator {
    sample_rate: f32,
    phase: f32,
    frequency: f32,
    enabled: bool,
}

impl TestSignalGenerator {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            phase: 0.0,
            frequency: 82.41,
            enabled: false,
        }
    }

    pub fn set_frequency(&mut self, freq: f32) {
        self.frequency = freq;
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.phase = 0.0;
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn generate_samples(&mut self, buffer: &mut [f32]) {
        if !self.enabled {
            buffer.fill(0.0);
            return;
        }

        let phase_delta = 2.0 * PI * self.frequency / self.sample_rate;

        for sample in buffer.iter_mut() {
            *sample = (self.phase).sin() * 0.5;
            self.phase += phase_delta;
            if self.phase >= 2.0 * PI {
                self.phase -= 2.0 * PI;
            }
        }
    }
}

pub const TEST_FREQUENCIES: &[(&str, f32)] = &[
    ("E1", 41.20),
    ("A1", 55.00),
    ("D2", 73.42),
    ("G2", 98.00),
    ("E2", 82.41),
    ("A2", 110.00),
    ("D3", 146.83),
    ("G3", 196.00),
    ("A4", 440.00),
];