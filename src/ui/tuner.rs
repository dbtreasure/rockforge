use eframe::egui::{self, Color32, FontId, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use crate::state::PitchEvent;

pub struct TunerPanel {
    smoothed_cents: f32,
}

impl TunerPanel {
    pub fn new() -> Self {
        Self {
            smoothed_cents: 0.0,
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, pitch_event: Option<PitchEvent>) {
        ui.vertical_centered(|ui| {
            ui.add_space(20.0);

            if let Some(event) = pitch_event {
                // Check if we have a valid pitch or just RMS data
                if event.freq_hz > 0.0 {
                    // Full pitch display
                    self.show_note_display(ui, &event);
                    ui.add_space(20.0);
                    self.show_tuning_bar(ui, &event);
                    ui.add_space(20.0);
                } else {
                    // No pitch, just show placeholder
                    self.show_no_pitch(ui);
                    ui.add_space(20.0);
                }
                // Always show metrics if we have RMS data
                self.show_metrics(ui, &event);
            } else {
                self.show_no_signal(ui);
            }
        });
    }

    fn show_note_display(&mut self, ui: &mut Ui, event: &PitchEvent) {
        let note_name = event.note_name();

        ui.label(
            egui::RichText::new(&note_name)
                .font(FontId::proportional(120.0))
                .color(self.get_note_color(event.cents))
        );

        ui.label(
            egui::RichText::new(format!("{:.1} Hz", event.freq_hz))
                .font(FontId::proportional(24.0))
                .color(Color32::from_gray(180))
        );

        let cents_text = if event.cents >= 0 {
            format!("+{} ¢", event.cents)
        } else {
            format!("{} ¢", event.cents)
        };

        ui.label(
            egui::RichText::new(cents_text)
                .font(FontId::proportional(20.0))
                .color(self.get_cents_color(event.cents))
        );
    }

    fn show_tuning_bar(&mut self, ui: &mut Ui, event: &PitchEvent) {
        self.smoothed_cents = self.smoothed_cents * 0.7 + event.cents as f32 * 0.3;

        let (response, painter) = ui.allocate_painter(
            Vec2::new(400.0, 60.0),
            Sense::hover(),
        );

        let rect = response.rect;
        let center_x = rect.center().x;
        let y = rect.center().y;

        painter.rect_filled(
            rect,
            4.0,
            Color32::from_gray(30),
        );

        let bar_width = rect.width() - 20.0;
        let bar_start = rect.left() + 10.0;
        let bar_end = rect.right() - 10.0;

        painter.line_segment(
            [Pos2::new(bar_start, y), Pos2::new(bar_end, y)],
            Stroke::new(2.0, Color32::from_gray(60)),
        );

        painter.line_segment(
            [Pos2::new(center_x, y - 15.0), Pos2::new(center_x, y + 15.0)],
            Stroke::new(2.0, Color32::from_gray(120)),
        );

        let markers = [-40, -30, -20, -10, 10, 20, 30, 40];
        for &cents_mark in &markers {
            let x = center_x + (cents_mark as f32 / 50.0) * (bar_width / 2.0);
            painter.line_segment(
                [Pos2::new(x, y - 8.0), Pos2::new(x, y + 8.0)],
                Stroke::new(1.0, Color32::from_gray(80)),
            );
        }

        let green_zone_width = (5.0 / 50.0) * (bar_width / 2.0);
        painter.rect_filled(
            Rect::from_min_size(
                Pos2::new(center_x - green_zone_width, rect.top() + 5.0),
                Vec2::new(green_zone_width * 2.0, rect.height() - 10.0),
            ),
            2.0,
            Color32::from_rgba_unmultiplied(0, 255, 0, 30),
        );

        let normalized_cents = self.smoothed_cents.clamp(-50.0, 50.0);
        let indicator_x = center_x + (normalized_cents / 50.0) * (bar_width / 2.0);
        let indicator_color = self.get_indicator_color(self.smoothed_cents as i16);

        painter.circle_filled(
            Pos2::new(indicator_x, y),
            8.0,
            indicator_color,
        );

        painter.circle_stroke(
            Pos2::new(indicator_x, y),
            8.0,
            Stroke::new(2.0, Color32::from_gray(200)),
        );
    }

    fn show_metrics(&self, ui: &mut Ui, event: &PitchEvent) {
        ui.horizontal(|ui| {
            ui.label(format!("Input Level: {:.1} dBFS", event.rms_db));

            let level_color = if event.rms_db > -6.0 {
                Color32::RED
            } else if event.rms_db > -12.0 {
                Color32::YELLOW
            } else {
                Color32::GREEN
            };

            self.draw_level_meter(ui, event.rms_db, level_color);
        });
    }

    fn draw_level_meter(&self, ui: &mut Ui, db: f32, color: Color32) {
        let (response, painter) = ui.allocate_painter(
            Vec2::new(200.0, 10.0),
            Sense::hover(),
        );

        let rect = response.rect;

        painter.rect_filled(
            rect,
            2.0,
            Color32::from_gray(30),
        );

        let normalized = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
        let fill_width = rect.width() * normalized;

        painter.rect_filled(
            Rect::from_min_size(
                rect.min,
                Vec2::new(fill_width, rect.height()),
            ),
            2.0,
            color,
        );
    }

    fn show_no_pitch(&self, ui: &mut Ui) {
        ui.label(
            egui::RichText::new("—")
                .font(FontId::proportional(120.0))
                .color(Color32::from_gray(80))
        );

        ui.add_space(20.0);

        ui.label(
            egui::RichText::new("Waiting for note...")
                .font(FontId::proportional(16.0))
                .color(Color32::from_gray(100))
        );
    }

    fn show_no_signal(&self, ui: &mut Ui) {
        ui.add_space(100.0);

        ui.label(
            egui::RichText::new("—")
                .font(FontId::proportional(120.0))
                .color(Color32::from_gray(80))
        );

        ui.add_space(20.0);

        ui.label(
            egui::RichText::new("No signal detected")
                .font(FontId::proportional(16.0))
                .color(Color32::from_gray(100))
        );
    }

    fn get_note_color(&self, cents: i16) -> Color32 {
        if cents.abs() <= 5 {
            Color32::from_rgb(0, 255, 0)
        } else if cents.abs() <= 10 {
            Color32::from_rgb(255, 255, 0)
        } else {
            Color32::from_rgb(255, 100, 100)
        }
    }

    fn get_cents_color(&self, cents: i16) -> Color32 {
        if cents.abs() <= 5 {
            Color32::from_rgb(100, 255, 100)
        } else if cents.abs() <= 15 {
            Color32::from_rgb(255, 200, 100)
        } else {
            Color32::from_rgb(255, 100, 100)
        }
    }

    fn get_indicator_color(&self, cents: i16) -> Color32 {
        if cents.abs() <= 5 {
            Color32::from_rgb(0, 255, 0)
        } else if cents.abs() <= 15 {
            Color32::from_rgb(255, 200, 0)
        } else {
            Color32::from_rgb(255, 50, 50)
        }
    }
}