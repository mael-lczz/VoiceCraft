//! Checks that an invisible ("ghost") root window keeps updating, so the floating panel can
//! live while the main window is closed. Prints frames per second, then quits.
#![allow(clippy::print_stdout)]
use std::time::Instant;

struct App {
    start: Instant,
    frames: u32,
    last: Instant,
    ghosted: bool,
    ui_frames: u32,
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frames += 1;
        let t = self.start.elapsed().as_secs_f32();
        if !self.ghosted && t > 1.5 {
            cv_platform_macos::shell::set_window_ghost("GhostCheck", true);
            cv_platform_macos::shell::deactivate_app();
            self.ghosted = true;
            // Repaints asked from another thread, like the app's services do.
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                loop {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    ctx.request_repaint();
                }
            });
            println!("ghosted at {t:.1}s");
        }
        if self.last.elapsed().as_secs_f32() >= 1.0 {
            println!(
                "t={t:.1}s logic frames: {} ui frames: {}",
                self.frames, self.ui_frames
            );
            self.frames = 0;
            self.ui_frames = 0;
            self.last = Instant::now();
        }
        if t > 12.0 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if !self.ghosted {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.ui_frames += 1;
        ui.label(format!("{:.1}", self.start.elapsed().as_secs_f32()));
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("GhostCheck")
            .with_inner_size([300.0, 200.0]),
        ..Default::default()
    };
    eframe::run_native(
        "GhostCheck",
        options,
        Box::new(|_| {
            Ok(Box::new(App {
                start: Instant::now(),
                frames: 0,
                last: Instant::now(),
                ghosted: false,
                ui_frames: 0,
            }))
        }),
    )
}
