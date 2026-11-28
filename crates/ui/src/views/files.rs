//! Transcribe a file: a drop zone (or "Choose a file"), the list of compatible formats, and the
//! progress of the file being transcribed. The result is a meeting.

use cv_domain::MeetingId;
use cv_domain::app::{Command, ModelState};
use egui::{Align, Layout, RichText, Sense, Stroke, Ui, vec2};

use crate::app::{CraftApp, Section};
use crate::icons::{self, Icon};
use crate::theme::{self, Tokens, size, space};
use crate::widgets;

/// State of the Files page.
#[derive(Debug, Default)]
pub struct FilesView {
    /// Job seen on the previous frame, to notice when it finished.
    running: Option<(MeetingId, String)>,
    /// Last file transcribed in this session (offers to open it).
    finished: Option<(MeetingId, String)>,
}

fn is_media(path: &std::path::Path) -> bool {
    path.extension().is_some_and(|e| {
        let e = e.to_string_lossy().to_lowercase();
        cv_platform_macos::shell::MEDIA_EXTENSIONS.contains(&e.as_str())
    })
}

pub fn show(ui: &mut Ui, app: &mut CraftApp) {
    let mut view = std::mem::take(&mut app.files);
    view.ui(ui, app);
    app.files = view;
}

impl FilesView {
    fn ui(&mut self, ui: &mut Ui, app: &mut CraftApp) {
        let t = theme::tokens(ui.ctx());
        self.track_job(app);
        let busy = app.state.file_job.as_ref().is_some_and(|j| !j.failed);
        let ready = app.state.model == ModelState::Ready;

        // Files dropped anywhere on the window while this page is shown.
        let dropped = ui.ctx().input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .find(|p| is_media(p))
        });
        if let Some(path) = dropped
            && ready
            && !busy
        {
            app.send(Command::TranscribeFile(path));
        }

        widgets::page_title(ui, &t, &app.t("title-files"));
        ui.label(widgets::muted(&t, app.t("files-intro")));
        ui.add_space(space::L);
        egui::ScrollArea::vertical()
            .id_salt("files-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.job_card(ui, app, &t);
                drop_zone(ui, app, &t, ready && !busy);
                ui.add_space(space::L);
                formats(ui, app, &t);
                ui.add_space(space::L);
            });
        if busy {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(250));
        }
    }

    fn track_job(&mut self, app: &CraftApp) {
        match &app.state.file_job {
            Some(job) if !job.failed => self.running = Some((job.meeting, job.name.clone())),
            Some(_) => self.running = None,
            None => {
                if let Some(done) = self.running.take() {
                    self.finished = Some(done);
                }
            }
        }
    }

    /// Progress of the current file, its error, or the last file transcribed.
    fn job_card(&mut self, ui: &mut Ui, app: &mut CraftApp, t: &Tokens) {
        if let Some(job) = app.state.file_job.clone() {
            let fill = if job.failed { t.sun } else { t.lilac };
            widgets::card_filled(ui, t, fill, |ui| {
                let text = if job.failed {
                    app.t_args("meetings-file-failed", &[("name", job.name.clone().into())])
                } else {
                    app.t_args(
                        "meetings-file-running",
                        &[
                            ("name", job.name.clone().into()),
                            ("percent", ((job.progress * 100.0).round() as usize).into()),
                        ],
                    )
                };
                ui.add(egui::Label::new(RichText::new(text).color(t.ink)).wrap());
                if !job.failed {
                    ui.add_space(space::XS);
                    widgets::progress_bar(ui, t, job.progress);
                }
                ui.add_space(space::S);
                let label = if job.failed {
                    app.t("common-close")
                } else {
                    app.t("meetings-file-stop")
                };
                if ui
                    .add(widgets::secondary_button(t, &label).small())
                    .clicked()
                {
                    app.send(Command::CancelFileJob);
                }
            });
            ui.add_space(space::L);
            return;
        }
        if let Some((id, name)) = self.finished.clone() {
            widgets::card_filled(ui, t, t.mint, |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(app.t_args("files-done", &[("name", name.into())]))
                            .color(t.ink),
                    )
                    .wrap(),
                );
                ui.add_space(space::S);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            widgets::primary_button(t, &app.t("files-open"))
                                .small()
                                .icon(Icon::Meetings),
                        )
                        .clicked()
                    {
                        app.section = Section::Meetings;
                        app.requested_meeting = Some(id);
                    }
                    if ui
                        .add(widgets::ghost_button(t, &app.t("common-close")).small())
                        .clicked()
                    {
                        self.finished = None;
                    }
                });
            });
            ui.add_space(space::L);
        }
    }
}

/// Closed outline of a rounded rectangle, as points (for a dashed border).
fn rounded_outline(r: egui::Rect, radius: f32) -> Vec<egui::Pos2> {
    use std::f32::consts::FRAC_PI_2;
    let radius = radius.min(r.width() / 2.0).min(r.height() / 2.0);
    let centres = [
        (egui::pos2(r.right() - radius, r.top() + radius), -FRAC_PI_2),
        (egui::pos2(r.right() - radius, r.bottom() - radius), 0.0),
        (
            egui::pos2(r.left() + radius, r.bottom() - radius),
            FRAC_PI_2,
        ),
        (
            egui::pos2(r.left() + radius, r.top() + radius),
            2.0 * FRAC_PI_2,
        ),
    ];
    let mut points = Vec::new();
    for (centre, start) in centres {
        for step in 0..=8 {
            let a = start + FRAC_PI_2 * step as f32 / 8.0;
            points.push(centre + radius * vec2(a.cos(), a.sin()));
        }
    }
    if let Some(first) = points.first().copied() {
        points.push(first);
    }
    points
}

/// Large dashed area: drop a file here, or choose one.
fn drop_zone(ui: &mut Ui, app: &mut CraftApp, t: &Tokens, enabled: bool) {
    let hovering = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
    let height = 240.0;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let (fill, line) = if hovering && enabled {
        (t.lilac, t.violet)
    } else {
        (t.surface, t.muted)
    };
    let painter = ui.painter();
    painter.rect_filled(rect, theme::radius::CARD, fill);
    painter.extend(egui::Shape::dashed_line(
        &rounded_outline(rect.shrink(1.0), f32::from(theme::radius::CARD) - 1.0),
        Stroke::new(1.5, line),
        8.0,
        6.0,
    ));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink(space::XL))
            .layout(Layout::top_down(Align::Center)),
    );
    child.add_space(space::M);
    icons::show(
        &mut child,
        Icon::Upload,
        40.0,
        if hovering { t.violet } else { t.ink },
    );
    child.add_space(space::S);
    child.label(
        RichText::new(app.t("files-drop"))
            .font(egui::FontId::new(size::TITLE, theme::serif()))
            .color(t.ink),
    );
    child.add_space(space::XS);
    let hint = if app.state.model == ModelState::Ready {
        app.t("files-drop-or")
    } else {
        app.t("files-model-needed")
    };
    child.label(widgets::muted(t, hint));
    child.add_space(space::S);
    if child
        .add_enabled(
            enabled,
            widgets::primary_button(t, &app.t("files-choose")).icon(Icon::File),
        )
        .clicked()
        && let Some(path) =
            cv_platform_macos::shell::choose_media_file(&app.t("meetings-file-choose"))
    {
        app.send(Command::TranscribeFile(path));
    }
}

/// Which files work, and what to expect.
fn formats(ui: &mut Ui, app: &CraftApp, t: &Tokens) {
    widgets::section_header(ui, t, &app.t("files-formats-title"));
    widgets::card(ui, t, |ui| {
        for (label_key, value_key) in [
            ("files-formats-audio-label", "files-formats-audio"),
            ("files-formats-video-label", "files-formats-video"),
            ("files-formats-length-label", "files-formats-length"),
            ("files-formats-result-label", "files-formats-result"),
        ] {
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(vec2(150.0, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(150.0);
                    ui.label(
                        RichText::new(app.t(label_key))
                            .family(theme::semibold())
                            .color(t.ink),
                    );
                });
                ui.add(egui::Label::new(RichText::new(app.t(value_key)).color(t.ink)).wrap());
            });
            ui.add_space(space::S);
        }
    });
}
