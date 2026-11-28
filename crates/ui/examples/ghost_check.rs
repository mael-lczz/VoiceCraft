//! Checks that an invisible ("ghost") root window keeps updating, so the floating panel can
//! live while the main window is closed. Prints frames per second, then quits.
#![allow(clippy::print_stdout)]
use std::time::Instant;

struct App {
    start: Instant,
    frames: u32,
    last: Instant,
    ghosted: bool,
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frames += 1;
        let t = self.start.elapsed().as_secs_f32();
        if !self.ghosted && t > 1.5 {
            cv_platform_macos::shell::set_window_ghost("GhostCheck", true);
            self.ghosted = true;
            println!("ghosted at {t:.1}s");
        }
        if self.last.elapsed().as_secs_f32() >= 1.0 {
            println!("t={t:.1}s frames in last second: {}", self.frames);
            self.frames = 0;
            self.last = Instant::now();
        }
        if t > 6.0 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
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
            }))
        }),
    )
}
