use anyhow::Result;
use crossbeam_channel::{Receiver, Sender};
use rtrb::{Consumer, RingBuffer};
use std::sync::{Arc, Mutex};
use std::thread;

use crate::audio::AudioInput;
use crate::calibration::CalibrationSettings;
use crate::dsp::{DspProcessor, midi_to_note_name};

#[cfg(feature = "test-signals")]
use crate::test_signals::TestSignalGenerator;

#[derive(Clone, Debug)]
pub struct PitchEvent {
    pub freq_hz: f32,
    pub midi_float: f32,
    pub midi_note: i32,
    pub cents: i16,
    pub rms: f32,
    pub rms_db: f32,
}

impl PitchEvent {
    pub fn note_name(&self) -> String {
        midi_to_note_name(self.midi_note)
    }
}

pub struct AppState {
    pub audio_status: Result<String>,
    audio_input: Arc<Mutex<AudioInput>>,
    pitch_sender: Sender<PitchEvent>,
    pitch_receiver: Receiver<PitchEvent>,
    _dsp_thread: Option<thread::JoinHandle<()>>,
    latest_pitch: Arc<Mutex<Option<PitchEvent>>>,
    calibration_settings: Arc<Mutex<CalibrationSettings>>,
    #[cfg(feature = "test-signals")]
    pub test_signal_generator: Arc<Mutex<TestSignalGenerator>>,
    #[cfg(feature = "test-signals")]
    _test_thread: Option<thread::JoinHandle<()>>,
}

impl AppState {
    pub fn new() -> Self {
        let (pitch_sender, pitch_receiver) = crossbeam_channel::unbounded();
        let latest_pitch = Arc::new(Mutex::new(None));

        let mut state = Self {
            audio_status: Err(anyhow::anyhow!("Not connected")),
            audio_input: Arc::new(Mutex::new(AudioInput::new())),
            pitch_sender,
            pitch_receiver,
            _dsp_thread: None,
            latest_pitch,
            calibration_settings: Arc::new(Mutex::new(CalibrationSettings::load())),
            #[cfg(feature = "test-signals")]
            test_signal_generator: Arc::new(Mutex::new(TestSignalGenerator::new(48000.0))),
            #[cfg(feature = "test-signals")]
            _test_thread: None,
        };

        #[cfg(not(feature = "test-signals"))]
        state.start_audio(None);

        #[cfg(feature = "test-signals")]
        state.start_test_mode();

        state
    }

    pub fn start_audio(&mut self, device_name: Option<String>) {
        let (producer, consumer) = RingBuffer::<f32>::new(480000);  // 10x buffer for safety

        let audio_input = self.audio_input.clone();
        let result = {
            let mut input = audio_input.lock().unwrap();
            input.start_input(device_name, producer)
        };

        match result {
            Ok(device) => {
                self.audio_status = Ok(device.clone());
                self.start_dsp_thread(consumer);
            }
            Err(e) => {
                self.audio_status = Err(e);
            }
        }
    }

    fn start_dsp_thread(&mut self, mut consumer: Consumer<f32>) {
        let pitch_sender = self.pitch_sender.clone();
        let latest_pitch = self.latest_pitch.clone();
        let calibration = self.calibration_settings.clone();

        self._dsp_thread = Some(thread::spawn(move || {
            let mut dsp = DspProcessor::new();
            let mut buffer = vec![0.0; 4096];  // Process in larger chunks
            let mut sample_count = 0usize;

            println!("DSP thread started");

            loop {
                // Try to read more samples at once to reduce overhead
                let chunk_size = consumer.slots();
                if chunk_size >= 1024 {  // Only process when we have enough data
                    match consumer.read_chunk(chunk_size.min(4096)) {
                        Ok(chunk) => {
                            let count = chunk.len();
                            sample_count += count;

                            // Copy chunk data to buffer
                            let mut max_sample = 0.0f32;
                            for (i, sample) in chunk.into_iter().enumerate() {
                                if i < buffer.len() {
                                    buffer[i] = sample;
                                    max_sample = max_sample.max(sample.abs());
                                }
                            }

                            // Debug: log every ~1 second
                            if sample_count % 48000 < count {
                                if max_sample > 0.0 {
                                    println!("DSP thread: {} samples, max: {:.6}, buffer fill: {}/{}",
                                             count, max_sample, consumer.slots(), 480000);
                                }
                            }

                            // Use calibration settings if available
                            let gate_threshold = calibration.lock().unwrap().gate_threshold_db;

                            if let Some(event) = dsp.process_samples_with_gate(&buffer[..count], gate_threshold) {
                                if sample_count % 48000 < count {
                                    println!("Pitch detected: {:.1} Hz, {} ({}¢)",
                                             event.freq_hz, event.note_name(), event.cents);
                                }
                                let _ = send_pitch_event(&pitch_sender, &latest_pitch, event);
                            }
                        }
                        Err(_) => {
                            // Buffer empty, wait a bit
                            thread::sleep(std::time::Duration::from_micros(500));
                        }
                    }
                } else {
                    // Not enough samples yet, wait briefly
                    thread::sleep(std::time::Duration::from_micros(100));
                }
            }
        }));
    }

    pub fn get_latest_pitch_event(&self) -> Option<PitchEvent> {
        while let Ok(event) = self.pitch_receiver.try_recv() {
            *self.latest_pitch.lock().unwrap() = Some(event.clone());
        }
        self.latest_pitch.lock().unwrap().clone()
    }

    pub fn list_audio_devices() -> Result<Vec<String>> {
        AudioInput::list_devices()
    }

    pub fn switch_device(&mut self, device_name: Option<String>) {
        self.start_audio(device_name);
    }

    pub fn apply_calibration(&mut self, settings: CalibrationSettings) {
        *self.calibration_settings.lock().unwrap() = settings;
    }

    #[cfg(feature = "test-signals")]
    fn start_test_mode(&mut self) {
        let (mut producer, consumer) = RingBuffer::<f32>::new(480000);  // 10x buffer for safety

        self.audio_status = Ok("Test Signal Generator".to_string());

        let test_gen = self.test_signal_generator.clone();
        self._test_thread = Some(thread::spawn(move || {
            let mut buffer = vec![0.0; 256];
            loop {
                {
                    let mut gen = test_gen.lock().unwrap();
                    if gen.is_enabled() {
                        gen.generate_samples(&mut buffer);
                        for sample in &buffer {
                            let _ = producer.push(*sample);
                        }
                    }
                }
                thread::sleep(std::time::Duration::from_micros(5333));
            }
        }));

        self.start_dsp_thread(consumer);
    }
}

fn send_pitch_event(
    sender: &Sender<PitchEvent>,
    latest: &Arc<Mutex<Option<PitchEvent>>>,
    event: PitchEvent,
) -> Result<()> {
    *latest.lock().unwrap() = Some(event.clone());
    sender.send(event)?;
    Ok(())
}