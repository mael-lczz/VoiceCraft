//! Draws every icon at three sizes on light and dark backgrounds and saves a PNG.
//! `cargo run -p cv-ui --example icons_gallery -- /path/to/out.png`

use cv_ui::egui::{self, Color32, RichText, ViewportCommand};
use cv_ui::icons::{self, Icon};

struct Gallery {
    out: std::path::PathBuf,
    frames: u32,
    shot: std::sync::Arc<std::sync::Mutex<Option<std::sync::Arc<egui::ColorImage>>>>,
}

impl Gallery {
    fn panel(ui: &mut egui::Ui, bg: Color32, ink: Color32) {
        egui::Frame::new()
            .fill(bg)
            .inner_margin(12.0)
            .show(ui, |ui| {
                ui.set_width(520.0);
                egui::Grid::new(ui.next_auto_id())
                    .spacing([14.0, 14.0])
                    .show(ui, |ui| {
                        for (i, icon) in Icon::ALL.iter().enumerate() {
                            ui.vertical_centered(|ui| {
                                ui.set_width(76.0);
                                ui.horizontal(|ui| {
                                    for size in [16.0, 20.0, 28.0] {
                                        icons::show(ui, *icon, size, ink);
                                    }
                                });
                                ui.label(RichText::new(format!("{icon:?}")).size(10.0).color(ink));
                            });
                            if i % 6 == 5 {
                                ui.end_row();
                            }
                        }
                    });
            });
    }
}

impl eframe::App for Gallery {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        ctx.request_repaint();
        ui.horizontal_top(|ui| {
            Self::panel(
                ui,
                Color32::from_rgb(0xFF, 0xFC, 0xEE),
                Color32::from_rgb(0x1B, 0x1A, 0x17),
            );
            Self::panel(
                ui,
                Color32::from_rgb(0x14, 0x12, 0x18),
                Color32::from_rgb(0xFF, 0xFC, 0xEE),
            );
        });
        self.frames += 1;
        if self.frames == 8 {
            let slot = self.shot.clone();
            ctx.request_screenshot(move |image| {
                if let Ok(mut s) = slot.lock() {
                    *s = Some(image);
                }
            });
        }
        let image = self.shot.lock().ok().and_then(|mut s| s.take());
        if let Some(image) = image {
            save_png(&self.out, &image);
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }
}

fn save_png(path: &std::path::Path, image: &egui::ColorImage) {
    let Ok(file) = std::fs::File::create(path) else {
        return;
    };
    let [w, h] = image.size;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), w as u32, h as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let Ok(mut writer) = encoder.write_header() else {
        return;
    };
    let bytes: Vec<u8> = image.pixels.iter().flat_map(|c| c.to_array()).collect();
    let _ = writer.write_image_data(&bytes);
}

fn main() -> eframe::Result {
    let out = std::env::args_os()
        .nth(1)
        .map_or_else(|| "icons_gallery.png".into(), Into::into);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1240.0, 380.0]),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native(
        "icons",
        options,
        Box::new(|_| {
            Ok(Box::new(Gallery {
                out,
                frames: 0,
                shot: Default::default(),
            }))
        }),
    )
}
