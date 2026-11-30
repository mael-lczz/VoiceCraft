//! Checks that the pill and the floating panel live on every desktop (Space): prints the state
//! of the app's windows while the pill appears, hides and the activation policy changes.
#![allow(clippy::print_stdout)]
use cv_platform_macos::pill::{self, PillState};
use cv_platform_macos::shell;
use std::time::{Duration, Instant};

const MAIN: &str = "PillSpacesMain";

struct App {
    start: Instant,
    step: usize,
}

fn meeting() -> PillState {
    PillState::Meeting {
        label: "0:01".into(),
        hint: String::new(),
        level: 0.1,
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        ctx.request_repaint_after(Duration::from_millis(100));
        let t = self.start.elapsed().as_secs_f32();
        let steps: [(f32, &str, fn()); 6] = [
            (1.0, "hidden at launch", || {}),
            (3.0, "ghost main + pill", || {
                shell::set_window_ghost(MAIN, true);
                pill::set(meeting());
            }),
            (6.0, "pill hidden", || pill::set(PillState::Hidden)),
            (9.0, "pill again", || pill::set(meeting())),
            (12.0, "main window back", || {
                shell::set_window_ghost(MAIN, false);
                shell::activate_app();
            }),
            (15.0, "main away, pill still shown", || {
                shell::set_window_ghost(MAIN, true);
                shell::deactivate_app();
            }),
        ];
        if let Some((at, label, act)) = steps.get(self.step)
            && t > *at
        {
            act();
            println!("STEP {label}");
            self.step += 1;
        }
        if t > 18.0 {
            std::process::exit(0);
        }
    }
    fn ui(&mut self, ui: &mut egui::Ui, _f: &mut eframe::Frame) {
        ui.label("main");
    }
}

fn main() -> eframe::Result {
    shell::set_dock_visible(false, || {});
    pill::install(|_| {});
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
            }))
        }),
    )
}
