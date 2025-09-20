use eframe::egui;
use anyhow::Result;

mod audio;
mod calibration;
mod dsp;
mod state;
mod ui;

#[cfg(feature = "test-signals")]
mod test_signals;

use calibration::{CalibrationWizard, CalibrationSettings};
use state::AppState;
use ui::tuner::TunerPanel;

fn main() -> Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([800.0, 600.0])
            .with_title("Bass Trainer"),
        ..Default::default()
    };

    eframe::run_native(
        "Bass Trainer",
        options,
        Box::new(|cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            Ok(Box::new(BassTrainerApp::new(cc)))
        }),
    ).map_err(|e| anyhow::anyhow!("Failed to run app: {}", e))
}

struct BassTrainerApp {
    state: AppState,
    tuner_panel: TunerPanel,
    available_devices: Vec<String>,
    selected_device: Option<String>,
    calibration_wizard: CalibrationWizard,
    show_calibration: bool,
}

impl BassTrainerApp {
    fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let state = AppState::new();
        let available_devices = AppState::list_audio_devices().unwrap_or_default();

        // Load saved calibration settings into the wizard
        let mut calibration_wizard = CalibrationWizard::new();
        calibration_wizard.settings = CalibrationSettings::load();

        Self {
            state,
            tuner_panel: TunerPanel::new(),
            available_devices,
            selected_device: None,
            calibration_wizard,
            show_calibration: false,
        }
    }

    fn refresh_devices(&mut self) {
        self.available_devices = AppState::list_audio_devices().unwrap_or_default();
    }
}

impl eframe::App for BassTrainerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(std::time::Duration::from_millis(16));

        let pitch_event = self.state.get_latest_pitch_event();

        egui::TopBottomPanel::top("top_panel").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Bass Trainer - Tuner");

                ui.separator();

                #[cfg(not(feature = "test-signals"))]
                {
                    ui.label("Input Device:");
                    egui::ComboBox::from_label("")
                        .selected_text(
                            self.selected_device.as_ref()
                                .unwrap_or(&"Default".to_string())
                        )
                        .show_ui(ui, |ui| {
                            if ui.selectable_value(&mut self.selected_device, None, "Default").clicked() {
                                self.state.switch_device(None);
                            }

                            ui.separator();

                            for device in self.available_devices.clone() {
                                if ui.selectable_value(
                                    &mut self.selected_device,
                                    Some(device.clone()),
                                    &device
                                ).clicked() {
                                    self.state.switch_device(Some(device));
                                }
                            }
                        });

                    if ui.button("Refresh").clicked() {
                        self.refresh_devices();
                    }

                    ui.separator();

                    if ui.button("🎚 Calibrate").clicked() {
                        self.show_calibration = !self.show_calibration;
                    }
                }

                #[cfg(feature = "test-signals")]
                {
                    ui.label("Test Mode");
                    ui.separator();

                    let mut gen = self.state.test_signal_generator.lock().unwrap();
                    let mut enabled = gen.is_enabled();
                    if ui.checkbox(&mut enabled, "Enable Test Signal").changed() {
                        gen.set_enabled(enabled);
                    }

                    if enabled {
                        ui.separator();
                        ui.label("Test Frequency:");
                        for (name, freq) in crate::test_signals::TEST_FREQUENCIES {
                            if ui.button(*name).clicked() {
                                gen.set_frequency(*freq);
                            }
                        }
                    }
                }
            });
        });

        // Show calibration window if enabled
        if self.show_calibration {
            egui::Window::new("Calibration Wizard")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    use calibration::CalibrationState;

                    // Update calibration with current RMS
                    if let Some(event) = &pitch_event {
                        self.calibration_wizard.update(event.rms_db);
                    }

                    ui.heading("Input Calibration");
                    ui.separator();

                    // Status message
                    ui.label(&self.calibration_wizard.message);

                    // Progress bar
                    let progress_bar = egui::ProgressBar::new(self.calibration_wizard.progress)
                        .show_percentage();
                    ui.add(progress_bar);

                    ui.separator();

                    // Control buttons
                    ui.horizontal(|ui| {
                        match self.calibration_wizard.state {
                            CalibrationState::NotStarted => {
                                if ui.button("Start Calibration").clicked() {
                                    self.calibration_wizard.start();
                                }
                            }
                            CalibrationState::Complete => {
                                if ui.button("Apply Settings").clicked() {
                                    // Apply the calibration settings to DSP
                                    self.state.apply_calibration(self.calibration_wizard.settings.clone());
                                    // Save settings to disk
                                    if let Err(e) = self.calibration_wizard.settings.save() {
                                        eprintln!("Failed to save calibration: {}", e);
                                    }
                                    self.show_calibration = false;
                                }
                                if ui.button("Recalibrate").clicked() {
                                    self.calibration_wizard.reset();
                                }
                            }
                            _ => {
                                if ui.button("Cancel").clicked() {
                                    self.calibration_wizard.reset();
                                    self.show_calibration = false;
                                }
                            }
                        }
                    });

                    // Show settings when complete
                    if self.calibration_wizard.is_complete() {
                        ui.separator();
                        ui.label("Calibration Results:");
                        ui.label(format!("• Noise floor: {:.1} dB",
                                       self.calibration_wizard.settings.noise_floor_db));
                        ui.label(format!("• Gate threshold: {:.1} dB",
                                       self.calibration_wizard.settings.gate_threshold_db));
                    }
                });
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            self.tuner_panel.ui(ui, pitch_event);
        });

        egui::TopBottomPanel::bottom("status_panel").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Status:");
                match &self.state.audio_status {
                    Ok(device) => {
                        ui.colored_label(egui::Color32::GREEN, format!("Connected: {}", device));
                        ui.label("• 48 kHz");
                    }
                    Err(e) => {
                        ui.colored_label(egui::Color32::RED, format!("Error: {}", e));
                    }
                }
            });
        });
    }
}
