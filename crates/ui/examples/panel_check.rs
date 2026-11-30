//! Checks the floating meeting panel's windows the way the app drives them: an invisible
//! ("ghost") main window, an always-on-top panel drawn from `logic`, the panel set to show on
//! every desktop, then "Stop" (panel gone, main window brought back). Prints each window's
//! state at each step, then quits.
#![allow(clippy::print_stdout)]
use std::time::Instant;

const MAIN: &str = "PanelCheckMain";
const PANEL: &str = "PanelCheckPanel";

struct App {
    start: Instant,
    step: u32,
    on_all_spaces: bool,
    stopped: bool,
    ui_frames_after_stop: u32,
}

fn report(label: &str) {
    println!("--- {label}");
    for line in cv_platform_macos::shell::window_report() {
        println!("    {line}");
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let t = self.start.elapsed().as_secs_f32();
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
        if self.step == 0 && t > 1.0 {
            cv_platform_macos::shell::set_window_ghost(MAIN, true);
            self.step = 1;
        }
        if !self.stopped {
            ctx.show_viewport_immediate(
                egui::ViewportId::from_hash_of("panel-check"),
                egui::ViewportBuilder::default()
                    .with_title(PANEL)
                    .with_inner_size([300.0, 200.0])
                    .with_resizable(false)
                    .with_window_level(egui::WindowLevel::AlwaysOnTop),
                |ui, _| {
                    egui::CentralPanel::default().show(ui, |ui| ui.label("panel"));
                },
            );
            if !self.on_all_spaces {
                self.on_all_spaces = cv_platform_macos::spaces::set_window_on_all_spaces(PANEL);
                println!(
                    "t={t:.2}s set_window_on_all_spaces -> {}",
                    self.on_all_spaces
                );
            }
        }
        if self.step == 1 && t > 3.0 {
            report("ghost main window + panel on every desktop");
            self.step = 2;
        }
        if self.step == 2 && t > 4.0 {
            // What the panel's Stop does.
            self.stopped = true;
            cv_platform_macos::shell::set_window_ghost(MAIN, false);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            cv_platform_macos::shell::activate_app();
            println!("t={t:.2}s stop: main window brought back");
            self.step = 3;
        }
        if self.step == 3 && t > 6.0 {
            report("after stop");
            println!("ui frames after stop: {}", self.ui_frames_after_stop);
            self.step = 4;
        }
        if t > 7.0 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if self.stopped {
            self.ui_frames_after_stop += 1;
        }
        ui.label("main");
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(MAIN)
            .with_inner_size([400.0, 300.0]),
        ..Default::default()
    };
    eframe::run_native(
        MAIN,
        options,
        Box::new(|_| {
            Ok(Box::new(App {
                start: Instant::now(),
                step: 0,
                on_all_spaces: false,
                stopped: false,
                ui_frames_after_stop: 0,
            }))
        }),
    )
}
