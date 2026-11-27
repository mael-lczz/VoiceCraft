//! Merge dialog: title, prompt choice (no editing here), progress.

use chrono::Local;
use cv_domain::app::{AiTask, Command, FailureKind};
use cv_domain::{MeetingId, PromptId};
use cv_storage::{Prompt, PromptKind};
use egui::{Align, Frame, Id, Layout, Margin, Modal, RichText, ScrollArea, Stroke, TextEdit, Ui};

use super::MeetingsView;
use crate::app::{CraftApp, Section};
use crate::theme::{self, Tokens, radius, size, space};
use crate::views::ai_failure_text;
use crate::views::settings::prompt_option_label;
use crate::widgets;

/// A merge that was sent and whose result we wait for.
struct Waiting {
    /// AI state when the button was pressed (it can still hold an older result).
    before: Option<AiTask>,
    seen_merging: bool,
}

pub struct MergeDialog {
    ids: Vec<MeetingId>,
    title: String,
    prompts: Vec<Prompt>,
    prompt: Option<PromptId>,
    waiting: Option<Waiting>,
    error: Option<FailureKind>,
}

impl MergeDialog {
    pub fn new(app: &mut CraftApp, ids: Vec<MeetingId>) -> Self {
        let prompts = match app.shared.storage.list_prompts(PromptKind::Merge) {
            Ok(list) => list,
            Err(_) => {
                app.notice = Some(app.t("common-error-generic"));
                Vec::new()
            }
        };
        let configured = app.settings.meetings.merge_prompt_id;
        let prompt = configured
            .filter(|id| prompts.iter().any(|p| p.id == *id))
            .or_else(|| default_prompt(&prompts));
        let date = Local::now().format(&app.t("date-format")).to_string();
        Self {
            ids,
            title: app.t_args("meetings-merged-default-title", &[("date", date.into())]),
            prompts,
            prompt,
            waiting: None,
            error: None,
        }
    }
}

fn default_prompt(prompts: &[Prompt]) -> Option<PromptId> {
    prompts
        .iter()
        .find(|p| p.is_default)
        .or_else(|| prompts.first())
        .map(|p| p.id)
}

enum Action {
    Confirm,
    Close,
    NewPrompt,
    Restore,
    CancelAi,
}

/// Draws the dialog if it is open and applies what the user did.
pub fn show(ui: &Ui, app: &mut CraftApp, view: &mut MeetingsView, t: &Tokens) {
    let Some(dialog) = view.merge.as_mut() else {
        return;
    };
    // Follow the progress of a running merge.
    let mut finished = None;
    if let Some(waiting) = dialog.waiting.as_mut() {
        let changed = app.state.ai != waiting.before;
        match &app.state.ai {
            Some(AiTask::Merging { .. }) => waiting.seen_merging = true,
            Some(AiTask::Done { meeting }) if waiting.seen_merging || changed => {
                finished = Some(*meeting);
            }
            Some(AiTask::Failed { kind }) if waiting.seen_merging || changed => {
                dialog.error = Some(*kind);
                dialog.waiting = None;
            }
            None if waiting.seen_merging => dialog.waiting = None,
            _ => {}
        }
    }
    if let Some(meeting) = finished {
        view.merge = None;
        view.open = Some(meeting);
        view.select.clear();
        view.reload = true;
        return;
    }

    let action = draw(ui, app, dialog, t);
    match action {
        None => {}
        Some(Action::Close) => view.merge = None,
        Some(Action::Restore) => dialog.prompt = default_prompt(&dialog.prompts),
        Some(Action::NewPrompt) => {
            view.merge = None;
            app.section = Section::Settings;
            app.settings_view.request_new_prompt(PromptKind::Merge);
        }
        Some(Action::CancelAi) => app.send(Command::CancelAi),
        Some(Action::Confirm) => {
            dialog.error = None;
            dialog.waiting = Some(Waiting {
                before: app.state.ai.clone(),
                seen_merging: false,
            });
            app.send(Command::Merge {
                meetings: dialog.ids.clone(),
                prompt: dialog.prompt,
                title: dialog.title.trim().to_owned(),
            });
        }
    }
}

fn draw(ui: &Ui, app: &CraftApp, dialog: &mut MergeDialog, t: &Tokens) -> Option<Action> {
    let frame = Frame::new()
        .fill(t.surface)
        .stroke(Stroke::new(theme::BORDER_WIDTH, t.border))
        .corner_radius(radius::CARD)
        .inner_margin(Margin::same(space::XL as i8));
    let busy = dialog.waiting.is_some();
    let mut action = None;
    let response = Modal::new(Id::unique("meetings-merge-dialog"))
        .frame(frame)
        .show(ui.ctx(), |ui| {
            ui.set_width(theme::MODAL_WIDTH + 120.0);
            ui.label(
                RichText::new(app.t_args(
                    "meetings-merge-title",
                    &[("count", dialog.ids.len().into())],
                ))
                .size(size::HEADING)
                .family(theme::semibold())
                .color(t.text),
            );
            ui.add_space(space::S);
            ui.label(widgets::muted(t, app.t("meetings-merge-keeps-originals")));
            ui.add_space(space::M);

            ui.label(app.t("meetings-merge-name"));
            ui.add_enabled(
                !busy,
                TextEdit::singleline(&mut dialog.title).desired_width(f32::INFINITY),
            );
            ui.add_space(space::S);

            ui.label(app.t("meetings-merge-prompt"));
            ui.add_enabled_ui(!busy, |ui| {
                ui.horizontal(|ui| {
                    let options: Vec<(Option<PromptId>, String)> = dialog
                        .prompts
                        .iter()
                        .map(|p| (Some(p.id), prompt_option_label(app, p)))
                        .collect();
                    if let Some(chosen) = widgets::dropdown(
                        ui,
                        "merge-prompt",
                        &app.t("meetings-merge-prompt"),
                        &dialog.prompt,
                        &options,
                    ) {
                        dialog.prompt = chosen;
                    }
                    if ui
                        .add(widgets::secondary_button(t, &app.t("prompts-new")))
                        .clicked()
                    {
                        action = Some(Action::NewPrompt);
                    }
                    if ui
                        .add(widgets::secondary_button(
                            t,
                            &app.t("prompts-restore-default"),
                        ))
                        .clicked()
                    {
                        action = Some(Action::Restore);
                    }
                });
            });
            ui.label(widgets::small_muted(t, app.t("meetings-merge-prompt-note")));

            if let Some(AiTask::Merging { partial }) = &app.state.ai
                && busy
            {
                ui.add_space(space::M);
                ui.label(widgets::muted(t, app.t("meetings-merge-running")));
                if !partial.is_empty() {
                    ScrollArea::vertical()
                        .id_salt("merge-partial")
                        .max_height(140.0)
                        .show(ui, |ui| ui.label(partial));
                }
            } else if busy {
                ui.add_space(space::M);
                ui.label(widgets::muted(t, app.t("meetings-merge-running")));
            }
            if let Some(kind) = dialog.error {
                ui.add_space(space::M);
                ui.label(widgets::error_text(t, ai_failure_text(app, kind)));
            }

            ui.add_space(space::L);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if busy {
                    if ui
                        .add(widgets::secondary_button(
                            t,
                            &app.t("meetings-merge-cancel-ai"),
                        ))
                        .clicked()
                    {
                        action = Some(Action::CancelAi);
                    }
                } else {
                    let valid = !dialog.title.trim().is_empty() && dialog.ids.len() >= 2;
                    if ui
                        .add_enabled(
                            valid,
                            widgets::primary_button(t, &app.t("meetings-merge-confirm")),
                        )
                        .clicked()
                    {
                        action = Some(Action::Confirm);
                    }
                    if ui
                        .add(widgets::secondary_button(t, &app.t("common-cancel")))
                        .clicked()
                    {
                        action = Some(Action::Close);
                    }
                }
            });
        });
    if action.is_none() && !busy && response.should_close() {
        action = Some(Action::Close);
    }
    action
}
