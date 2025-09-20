use std::collections::VecDeque;
use std::time::{Duration, Instant};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CalibrationState {
    NotStarted,
    MeasuringNoise,     // Step 1: Measure ambient noise
    WaitingForE,        // Step 2: Wait for user to play E
    MeasuringE,         // Step 3: Measure E string level
    Complete,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CalibrationSettings {
    pub noise_floor_db: f32,
    pub gate_threshold_db: f32,
    pub target_level_db: f32,
    pub recommended_gain: f32,
}

impl Default for CalibrationSettings {
    fn default() -> Self {
        Self {
            noise_floor_db: -60.0,
            gate_threshold_db: -50.0,
            target_level_db: -12.0,
            recommended_gain: 0.5,
        }
    }
}

impl CalibrationSettings {
    fn config_path() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("bass-trainer")
            .join("calibration.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if path.exists() {
            if let Ok(contents) = fs::read_to_string(&path) {
                if let Ok(settings) = serde_json::from_str(&contents) {
                    println!("Loaded calibration settings from {:?}", path);
                    return settings;
                }
            }
        }
        println!("Using default calibration settings");
        Self::default()
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)?;
        fs::write(&path, json)?;
        println!("Saved calibration settings to {:?}", path);
        Ok(())
    }
}

pub struct CalibrationWizard {
    pub state: CalibrationState,
    pub settings: CalibrationSettings,
    start_time: Option<Instant>,
    noise_samples: VecDeque<f32>,
    signal_samples: VecDeque<f32>,
    pub progress: f32,
    pub message: String,
}

impl CalibrationWizard {
    pub fn new() -> Self {
        Self {
            state: CalibrationState::NotStarted,
            settings: CalibrationSettings::default(),
            start_time: None,
            noise_samples: VecDeque::with_capacity(240),  // 5 seconds at ~48 updates/sec
            signal_samples: VecDeque::with_capacity(240),
            progress: 0.0,
            message: "Click 'Start Calibration' to begin".to_string(),
        }
    }

    pub fn start(&mut self) {
        self.state = CalibrationState::MeasuringNoise;
        self.start_time = Some(Instant::now());
        self.noise_samples.clear();
        self.signal_samples.clear();
        self.progress = 0.0;
        self.message = "Please keep your strings muted for 5 seconds...".to_string();
    }

    pub fn update(&mut self, current_rms_db: f32) {
        match self.state {
            CalibrationState::NotStarted => {}

            CalibrationState::MeasuringNoise => {
                self.noise_samples.push_back(current_rms_db);

                if let Some(start) = self.start_time {
                    let elapsed = Instant::now().duration_since(start);
                    self.progress = (elapsed.as_secs_f32() / 5.0).min(1.0);

                    if elapsed >= Duration::from_secs(5) {
                        // Calculate noise floor (95th percentile to be safe)
                        let mut sorted: Vec<f32> = self.noise_samples.iter().copied().collect();
                        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
                        let percentile_95 = sorted.len() * 95 / 100;
                        self.settings.noise_floor_db = sorted[percentile_95];

                        // Set gate 10dB above noise floor
                        self.settings.gate_threshold_db = self.settings.noise_floor_db + 10.0;

                        self.state = CalibrationState::WaitingForE;
                        self.start_time = Some(Instant::now());
                        self.progress = 0.0;
                        self.message = format!(
                            "Noise floor: {:.1} dB. Now play open E string (low E) as loud as comfortable",
                            self.settings.noise_floor_db
                        );
                    }
                }
            }

            CalibrationState::WaitingForE => {
                // Wait for signal significantly above noise floor
                if current_rms_db > self.settings.noise_floor_db + 20.0 {
                    self.state = CalibrationState::MeasuringE;
                    self.start_time = Some(Instant::now());
                    self.signal_samples.clear();
                    self.message = "Good! Keep playing the E string steadily...".to_string();
                }

                // Timeout after 10 seconds
                if let Some(start) = self.start_time {
                    if Instant::now().duration_since(start) >= Duration::from_secs(10) {
                        self.message = "No signal detected. Please play louder or check your input.".to_string();
                        self.start_time = Some(Instant::now());
                    }
                }
            }

            CalibrationState::MeasuringE => {
                self.signal_samples.push_back(current_rms_db);

                if let Some(start) = self.start_time {
                    let elapsed = Instant::now().duration_since(start);
                    self.progress = (elapsed.as_secs_f32() / 3.0).min(1.0);

                    if elapsed >= Duration::from_secs(3) {
                        // Calculate average signal level
                        let avg_signal: f32 = self.signal_samples.iter().sum::<f32>()
                            / self.signal_samples.len() as f32;

                        // Calculate recommended gain adjustment
                        let current_headroom = self.settings.target_level_db - avg_signal;
                        if current_headroom < 0.0 {
                            // Signal too hot
                            self.settings.recommended_gain = 0.8;
                            self.message = format!(
                                "Signal too hot ({:.1} dB)! Reduce Scarlett gain slightly.",
                                avg_signal
                            );
                        } else if current_headroom > 20.0 {
                            // Signal too weak
                            self.settings.recommended_gain = 1.5;
                            self.message = format!(
                                "Signal weak ({:.1} dB). Increase Scarlett gain.",
                                avg_signal
                            );
                        } else {
                            // Good level
                            self.settings.recommended_gain = 1.0;
                            self.message = format!(
                                "Perfect! Signal at {:.1} dB. Calibration complete.",
                                avg_signal
                            );
                        }

                        self.state = CalibrationState::Complete;
                        self.progress = 1.0;
                    }
                }
            }

            CalibrationState::Complete => {}
        }
    }

    pub fn reset(&mut self) {
        self.state = CalibrationState::NotStarted;
        self.start_time = None;
        self.noise_samples.clear();
        self.signal_samples.clear();
        self.progress = 0.0;
        self.message = "Click 'Start Calibration' to begin".to_string();
    }

    pub fn is_complete(&self) -> bool {
        self.state == CalibrationState::Complete
    }
}