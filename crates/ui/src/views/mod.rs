//! Screens of the main window.

pub mod files;
pub mod history;
pub mod home;
pub mod meetings;
pub mod onboarding;
pub mod search;
pub mod settings;
pub mod stats;
pub mod vocabulary;

use cv_domain::app::{FailureKind, ModelFailure, ModelState, Permission};

use crate::app::CraftApp;
use crate::format::{megabytes, num};
use crate::widgets::TagKind;

/// One-line, user-facing description of the model state.
pub fn model_status_text(app: &CraftApp, model: &ModelState) -> String {
    match model {
        ModelState::Unknown => app.t("model-unknown"),
        ModelState::Missing => app.t("model-missing"),
        ModelState::Downloading { downloaded, total } => app.t_args(
            "model-downloading",
            &[
                ("done", num(megabytes(*downloaded))),
                ("total", num(megabytes(*total))),
            ],
        ),
        ModelState::Verifying => app.t("model-verifying"),
        ModelState::Loading => app.t("model-loading"),
        ModelState::Ready => app.t("model-ready"),
        ModelState::Failed(failure) => model_failure_text(app, failure),
    }
}

/// Colour of the badge showing a permission state.
pub fn permission_tag(permission: Permission) -> TagKind {
    match permission {
        Permission::Granted => TagKind::Mint,
        Permission::Denied => TagKind::Coral,
        Permission::NotAsked => TagKind::Sun,
        Permission::Unknown => TagKind::Lilac,
    }
}

/// Short label key and colour of the model state tag (sidebar footer, Home).
pub fn model_tag(model: &ModelState) -> (&'static str, TagKind) {
    match model {
        ModelState::Ready => ("model-tag-ready", TagKind::Mint),
        ModelState::Missing => ("model-tag-missing", TagKind::Sun),
        ModelState::Downloading { .. } => ("model-tag-downloading", TagKind::Sun),
        ModelState::Verifying | ModelState::Loading => ("model-tag-loading", TagKind::Sun),
        ModelState::Failed(_) => ("model-tag-failed", TagKind::Coral),
        ModelState::Unknown => ("model-tag-unknown", TagKind::Lilac),
    }
}

/// When the automatic summary is on but the user has not agreed to the online service yet: a
/// card naming the service, with Allow and "No" (which turns the automatic summary off). With
/// `meeting`, Allow also writes the summary of that meeting. Returns whether one was asked for.
pub fn auto_summary_question(
    ui: &mut egui::Ui,
    app: &mut CraftApp,
    t: &crate::theme::Tokens,
    meeting: Option<(cv_domain::MeetingId, Option<cv_domain::PromptId>)>,
) -> bool {
    use crate::theme::space;
    use crate::widgets;
    let cv_domain::AutoSummary::NeedsConsent(service) = app.settings.auto_summary() else {
        return false;
    };
    // Without a key nothing can be sent: there is nothing to agree to in a meeting.
    if meeting.is_some() && !app.state.api_keys.get(app.settings.ai.provider) {
        return false;
    }
    let (mut allow, mut refuse) = (false, false);
    widgets::card(ui, t, |ui| {
        ui.label(app.t_args(
            "auto-summary-question",
            &[("service", service.clone().into())],
        ));
        ui.add_space(space::S);
        ui.horizontal_wrapped(|ui| {
            let label = app.t(if meeting.is_some() {
                "auto-summary-allow-now"
            } else {
                "auto-summary-allow"
            });
            allow = ui.add(widgets::primary_button(t, &label)).clicked();
            refuse = ui
                .add(widgets::secondary_button(t, &app.t("auto-summary-refuse")))
                .clicked();
        });
    });
    ui.add_space(space::S);
    if refuse {
        app.edit_settings(|s| s.meetings.auto_summary = false);
    }
    if !allow {
        return false;
    }
    app.edit_settings(|s| s.meetings.auto_summary_consent = Some(service));
    if let Some((meeting, prompt)) = meeting {
        app.send(cv_domain::app::Command::Summarize { meeting, prompt });
    }
    meeting.is_some()
}

/// Message for a failed download or load.
pub fn model_failure_text(app: &CraftApp, failure: &ModelFailure) -> String {
    match failure {
        ModelFailure::Offline => app.t("model-failed-offline"),
        ModelFailure::DiskFull {
            needed_mb,
            available_mb,
        } => app.t_args(
            "model-failed-disk-full",
            &[
                ("needed", num(*needed_mb)),
                ("available", num(*available_mb)),
            ],
        ),
        ModelFailure::Corrupted => app.t("model-failed-corrupted"),
        ModelFailure::LoadFailed => app.t("model-failed-load"),
        ModelFailure::Other => app.t("model-failed-other"),
    }
}

/// State text of a permission row.
pub fn permission_text(app: &CraftApp, permission: Permission) -> String {
    match permission {
        Permission::Granted => app.t("permission-granted"),
        Permission::Denied => app.t("permission-denied"),
        Permission::NotAsked => app.t("permission-not-asked"),
        Permission::Unknown => app.t("permission-unknown"),
    }
}

/// Message for a failed AI request (summary, merge, provider test).
pub fn ai_failure_text(app: &CraftApp, kind: FailureKind) -> String {
    match kind {
        FailureKind::AiOffline => app.t("ai-error-offline"),
        FailureKind::AiAuth => app.t("ai-error-auth"),
        FailureKind::AiModelNotFound => app.t("ai-error-model-not-found"),
        FailureKind::AiRateLimited => app.t("ai-error-rate-limited"),
        FailureKind::AiBilling => app.t("ai-error-billing"),
        FailureKind::AiRefused => app.t("ai-error-refused"),
        FailureKind::AiNoKey => app.t("ai-error-no-key"),
        FailureKind::AiBusy => app.t("ai-error-busy"),
        _ => app.t("ai-error-other"),
    }
}

/// Confirms a deletion of dictations or meetings and, unless the user ticked "Don't ask again"
/// before, asks whether their statistics are kept. `None` while open, `Some(None)` when
/// cancelled, `Some(Some(keep_stats))` to delete. A "Don't ask again" answer is saved.
pub fn confirm_deletion(
    ctx: &egui::Context,
    app: &mut CraftApp,
    t: &crate::theme::Tokens,
    id: egui::Id,
    title: &str,
    body: &str,
) -> Option<Option<bool>> {
    use cv_domain::DeletedStats;
    let remembered = app.settings.history.deleted_stats;
    // (keep the statistics, don't ask again), kept while the box is open.
    let state_id = id.with("stats-choice");
    let (mut keep, mut remember) = ctx.data_mut(|d| *d.get_temp_mut_or(state_id, (true, false)));
    let keep_label = app.t("delete-stats-keep");
    let keep_hint = app.t("delete-stats-keep-hint");
    let remember_label = app.t("delete-stats-remember");
    let remember_hint = app.t("delete-stats-remember-hint");
    let note = match remembered {
        DeletedStats::Ask => None,
        DeletedStats::Keep => Some(app.t("delete-stats-kept-note")),
        DeletedStats::Erase => Some(app.t("delete-stats-erased-note")),
    };
    let text = crate::widgets::ConfirmText {
        title,
        body,
        confirm: &app.t("common-delete"),
        cancel: &app.t("common-cancel"),
    };
    let decision = crate::widgets::confirm_modal_with(ctx, t, id, &text, |ui| {
        if let Some(note) = &note {
            ui.add_space(crate::theme::space::XS);
            ui.label(crate::widgets::small_muted(t, note));
            return;
        }
        ui.add_space(crate::theme::space::M);
        crate::widgets::check_row(ui, t, &mut keep, &keep_label, Some(&keep_hint));
        ui.add_space(crate::theme::space::S);
        crate::widgets::check_row(ui, t, &mut remember, &remember_label, Some(&remember_hint));
    });
    let Some(confirmed) = decision else {
        ctx.data_mut(|d| d.insert_temp(state_id, (keep, remember)));
        return None;
    };
    ctx.data_mut(|d| d.remove::<(bool, bool)>(state_id));
    if !confirmed {
        return Some(None);
    }
    let keep_stats = match remembered {
        DeletedStats::Ask => keep,
        DeletedStats::Keep => true,
        DeletedStats::Erase => false,
    };
    if remembered == DeletedStats::Ask && remember {
        let choice = if keep {
            DeletedStats::Keep
        } else {
            DeletedStats::Erase
        };
        app.edit_settings(|s| s.history.deleted_stats = choice);
    }
    Some(Some(keep_stats))
}

/// Shown when Accessibility is denied: with local (ad hoc) signing macOS can keep an entry
/// from an older build that no longer matches, so the switch looks on but is ignored.
pub fn accessibility_denied_help(ui: &mut egui::Ui, app: &CraftApp, t: &crate::theme::Tokens) {
    ui.add_space(crate::theme::space::XS);
    ui.label(crate::widgets::muted(
        t,
        app.t("permission-accessibility-stale-help"),
    ));
    if ui
        .add(crate::widgets::secondary_button(
            t,
            &app.t("permission-relaunch"),
        ))
        .clicked()
    {
        app.send(cv_domain::app::Command::Relaunch);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cv_domain::app::ModelFailure;

    #[test]
    fn permission_tags_follow_the_state() {
        assert_eq!(permission_tag(Permission::Granted), TagKind::Mint);
        assert_eq!(permission_tag(Permission::Denied), TagKind::Coral);
        assert_eq!(permission_tag(Permission::NotAsked), TagKind::Sun);
        assert_eq!(permission_tag(Permission::Unknown), TagKind::Lilac);
    }

    #[test]
    fn model_tags_follow_the_state() {
        assert_eq!(model_tag(&ModelState::Ready).1, TagKind::Mint);
        assert_eq!(model_tag(&ModelState::Missing).1, TagKind::Sun);
        assert_eq!(
            model_tag(&ModelState::Downloading {
                downloaded: 1,
                total: 2
            })
            .0,
            "model-tag-downloading"
        );
        assert_eq!(model_tag(&ModelState::Loading).0, "model-tag-loading");
        assert_eq!(
            model_tag(&ModelState::Failed(ModelFailure::Offline)).1,
            TagKind::Coral
        );
        assert_eq!(model_tag(&ModelState::Unknown).1, TagKind::Lilac);
    }
}
