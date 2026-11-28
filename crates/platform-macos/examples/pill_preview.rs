//! Renders every pill state to PNG: `cargo run -p cv-platform-macos --example pill_preview -- <dir>`
#![allow(clippy::print_stdout, clippy::unwrap_used, clippy::expect_used)]
use cv_platform_macos::pill::{PillState, preview_png};
use objc2::MainThreadMarker;

fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).expect("dir"));
    std::fs::create_dir_all(&dir).unwrap();
    let mtm = MainThreadMarker::new().expect("main thread");
    let speech: Vec<f32> = (0..11)
        .map(|i| [0.2, 0.5, 0.9, 0.7, 0.4, 0.8, 1.0, 0.6, 0.3, 0.7, 0.5][i])
        .collect();
    let silence = vec![0.0f32; 11];
    let shots: Vec<(&str, PillState, bool, Vec<f32>, f64)> = vec![
        (
            "1-resting",
            PillState::Resting {
                hint: "Maintenez ⌥ Espace pour dicter".into(),
            },
            false,
            vec![],
            1.0,
        ),
        (
            "2-resting-hover",
            PillState::Resting {
                hint: "Maintenez ⌥ Espace pour dicter".into(),
            },
            true,
            vec![],
            1.0,
        ),
        (
            "3-recording-voice",
            PillState::Recording {
                level: 0.8,
                preview: String::new(),
            },
            false,
            speech,
            1.0,
        ),
        (
            "4-recording-silence",
            PillState::Recording {
                level: 0.0,
                preview: String::new(),
            },
            false,
            silence,
            1.3,
        ),
        (
            "5-transcribing",
            PillState::Transcribing,
            false,
            vec![],
            0.2,
        ),
        ("6-done", PillState::Done, false, vec![], 1.0),
        (
            "7-nothing-heard",
            PillState::Message {
                text: "Rien entendu… rapprochez-vous un peu".into(),
                error: false,
                shake: true,
            },
            false,
            vec![],
            2.0,
        ),
        (
            "8-error",
            PillState::Message {
                text: "Accès au micro nécessaire".into(),
                error: true,
                shake: false,
            },
            false,
            vec![],
            2.0,
        ),
        (
            "9-meeting",
            PillState::Meeting {
                label: "Réunion · 12:34".into(),
                hint: String::new(),
                level: 0.5,
            },
            false,
            vec![0.2, 0.5, 0.8, 0.4, 0.6, 0.3, 0.7, 0.5, 0.9, 0.4, 0.5],
            0.3,
        ),
        (
            "9b-meeting-hover",
            PillState::Meeting {
                label: "Réunion · 12:34".into(),
                hint: String::new(),
                level: 0.5,
            },
            true,
            vec![0.2, 0.5, 0.8, 0.4, 0.6, 0.3, 0.7, 0.5, 0.9, 0.4, 0.5],
            0.3,
        ),
        (
            "3b-recording-preview",
            PillState::Recording {
                level: 0.6,
                preview: "Bonjour Anna, je voulais te dire que la réunion de demain est déplacée à quinze heures".into(),
            },
            false,
            vec![0.3, 0.6, 0.8, 0.5, 0.7, 0.4, 0.6, 0.5, 0.8, 0.6, 0.5],
            1.0,
        ),
        (
            "9d-call-suggestion",
            PillState::Suggest {
                text: "Appel Zoom détecté".into(),
                action: "Enregistrer".into(),
            },
            false,
            vec![],
            1.0,
        ),
        (
            "9c-meeting-quiet",
            PillState::Meeting {
                label: "Réunion · 12:34".into(),
                hint: String::new(),
                level: 0.0,
            },
            false,
            vec![0.0; 11],
            0.3,
        ),
    ];
    for (name, state, hovered, levels, secs) in shots {
        let ok = preview_png(
            mtm,
            state,
            hovered,
            &levels,
            secs,
            &dir.join(format!("{name}.png")),
        );
        println!("{name}: {ok}");
    }
}
