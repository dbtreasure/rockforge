use anyhow::{anyhow, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Stream, StreamConfig, SampleRate};
use rtrb::Producer;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

pub struct AudioInput {
    stream: Option<Stream>,
    device_name: String,
    is_running: Arc<AtomicBool>,
}

impl AudioInput {
    pub fn new() -> Self {
        Self {
            stream: None,
            device_name: String::new(),
            is_running: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn start_input(
        &mut self,
        device_name: Option<String>,
        mut producer: Producer<f32>,
    ) -> Result<String> {
        self.stop();

        let host = cpal::default_host();

        let device = if let Some(name) = device_name {
            host.input_devices()?
                .find(|d| d.name().unwrap_or_default() == name)
                .ok_or_else(|| anyhow!("Device '{}' not found", name))?
        } else {
            host.default_input_device()
                .ok_or_else(|| anyhow!("No default input device available"))?
        };

        self.device_name = device.name().unwrap_or_else(|_| "Unknown".to_string());

        let mut supported_configs = device.supported_input_configs()?;
        let config = supported_configs
            .find(|c| {
                c.channels() >= 1 &&
                c.min_sample_rate() <= SampleRate(48000) &&
                c.max_sample_rate() >= SampleRate(48000)
            })
            .ok_or_else(|| anyhow!("No suitable config found for 48kHz"))?
            .with_sample_rate(SampleRate(48000));

        let stream_config = StreamConfig {
            channels: config.channels(),
            sample_rate: config.sample_rate(),
            buffer_size: cpal::BufferSize::Default,
        };

        let channels = config.channels() as usize;
        println!("Device: {} - Channels: {}, Sample Rate: {}",
                 self.device_name, channels, config.sample_rate().0);

        let is_running = self.is_running.clone();
        is_running.store(true, Ordering::SeqCst);

        let err_fn = |err| eprintln!("Audio stream error: {}", err);

        // Add a sample counter for debugging
        let sample_count = Arc::new(AtomicUsize::new(0));
        let sample_count_clone = sample_count.clone();

        let stream = device.build_input_stream(
            &stream_config,
            move |data: &[f32], _: &_| {
                if !is_running.load(Ordering::SeqCst) {
                    return;
                }

                let count = sample_count_clone.fetch_add(1, Ordering::SeqCst);

                // Reduced debug logging
                if count % 2000 == 0 && false {  // Disabled for now
                    let max_sample = data.iter().fold(0.0f32, |max, &x| max.max(x.abs()));
                    if max_sample > 0.0 {
                        println!("Audio callback: {} samples, max amplitude: {:.6}, channels: {}",
                                 data.len(), max_sample, channels);
                    }
                }

                // For Scarlett interfaces, try different channel strategies
                for frame in data.chunks(channels) {
                    let sample = if channels == 2 && frame.len() >= 2 {
                        // Check which channel has signal
                        let ch1_abs = frame[0].abs();
                        let ch2_abs = frame[1].abs();

                        // Log if we have any significant signal (disabled)
                        if count % 2000 == 0 && false && (ch1_abs > 0.001 || ch2_abs > 0.001) {
                            println!("  Ch1: {:.6}, Ch2: {:.6}", ch1_abs, ch2_abs);
                        }

                        // For Scarlett 2i2, Input 1 is usually left channel (frame[0])
                        // Just use channel 1 since that's where the bass is plugged in
                        frame[0]
                    } else if channels == 1 {
                        frame[0]
                    } else {
                        // For multi-channel, just take first channel
                        frame.first().copied().unwrap_or(0.0)
                    };

                    if producer.push(sample).is_err() {
                        if count % 1000 == 0 {
                            println!("Warning: Ring buffer full");
                        }
                    }
                }
            },
            err_fn,
            None,
        )?;

        stream.play()?;
        self.stream = Some(stream);

        Ok(self.device_name.clone())
    }

    pub fn stop(&mut self) {
        self.is_running.store(false, Ordering::SeqCst);
        if let Some(stream) = self.stream.take() {
            let _ = stream.pause();
        }
    }

    pub fn list_devices() -> Result<Vec<String>> {
        let host = cpal::default_host();
        let devices = host.input_devices()?
            .filter_map(|d| d.name().ok())
            .collect();
        Ok(devices)
    }

    pub fn get_device_name(&self) -> &str {
        &self.device_name
    }
}

impl Drop for AudioInput {
    fn drop(&mut self) {
        self.stop();
    }
}