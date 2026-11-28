//! The chat box used by a meeting's Chat tab and by "Ask all meetings": suggested questions,
//! the conversation (questions as bubbles, answers as Markdown cards), the input row and the
//! "clear the conversation" confirmation.

use cv_domain::app::{AiTask, Command};
use cv_storage::ChatMessage;
use egui::{Align, Id, Key, Layout, Margin, RichText, ScrollArea, TextEdit, Ui, vec2};

use super::detail::ai_busy;
use crate::app::CraftApp;
use crate::markdown;
use crate::theme::{CONTROL_HEIGHT, Tokens, size, space};
use crate::views::ai_failure_text;
use crate::widgets;

/// Answers' "Copied" feedback ids: `-(CHAT_COPY_BASE + message id)`.
const CHAT_COPY_BASE: i64 = 100;

/// Editing state of one chat box.
#[derive(Debug, Default)]
pub struct ChatBox {
    pub question: String,
    pub confirm_clear: bool,
    /// Give the keyboard focus to the question field on the next frame.
    pub focus: bool,
    /// A question was sent from this box, so an AI failure belongs to it.
    pub requested: bool,
}

/// What a chat box shows.
pub struct ChatData<'a> {
    /// Distinguishes the widget ids of different chats.
    pub scope: i64,
    pub messages: &'a [ChatMessage],
    /// Answer being written (empty while thinking), if this chat is the one answering.
    pub answering: Option<String>,
    pub empty_body: String,
    pub clear_body: String,
    pub hint: String,
    /// Narrow window (floating panel): no "clear" button, smaller suggestions area.
    pub compact: bool,
}

/// What the user did.
pub enum ChatEvent {
    Send(String),
    Clear,
}

/// Built-in questions of the Chat tab (i18n keys).
pub const DEFAULT_CHAT_SUGGESTIONS: [&str; 3] = [
    "meetings-chat-suggest-decisions",
    "meetings-chat-suggest-actions",
    "meetings-chat-suggest-missed",
];

/// Questions offered in the Chat tab: the user's own (Settings › Prompts › Questions), or the
/// built-in ones in the interface language.
pub fn chat_suggestions(app: &CraftApp) -> Vec<String> {
    match &app.settings.meetings.chat_suggestions {
        Some(list) => list
            .iter()
            .map(|q| q.trim().to_owned())
            .filter(|q| !q.is_empty())
            .collect(),
        None => DEFAULT_CHAT_SUGGESTIONS.iter().map(|k| app.t(k)).collect(),
    }
}

pub fn show(
    ui: &mut Ui,
    app: &mut CraftApp,
    t: &Tokens,
    cb: &mut ChatBox,
    data: &ChatData<'_>,
) -> Option<ChatEvent> {
    let busy = ai_busy(app);
    let failure = match &app.state.ai {
        Some(AiTask::Failed { kind }) if cb.requested => Some(*kind),
        _ => None,
    };
    let input_height = CONTROL_HEIGHT + space::XL;
    let list_height = (ui.available_height() - input_height).max(120.0);
    let mut send: Option<String> = None;
    let mut event = None;

    ScrollArea::vertical()
        .id_salt(("chat", data.scope))
        .auto_shrink([false, false])
        .max_height(list_height)
        .stick_to_bottom(true)
        .show(ui, |ui| {
            if data.messages.is_empty() && data.answering.is_none() {
                if data.compact {
                    ui.add(egui::Label::new(widgets::muted(t, &data.empty_body)).wrap());
                } else {
                    widgets::empty_state(
                        ui,
                        t,
                        &app.t("meetings-chat-empty-title"),
                        Some(&data.empty_body),
                    );
                }
                ui.add_space(space::L);
                ui.vertical_centered(|ui| {
                    for text in chat_suggestions(app) {
                        if ui
                            .add_enabled(!busy, widgets::secondary_button(t, &text).small())
                            .clicked()
                        {
                            send = Some(text);
                        }
                        ui.add_space(space::XS);
                    }
                });
                return;
            }
            for message in data.messages {
                if message.from_user {
                    user_bubble(ui, t, &message.text);
                } else {
                    let copy_id = -(CHAT_COPY_BASE + message.id);
                    let label = if app.is_copied(ui.ctx(), copy_id) {
                        app.t("common-copied")
                    } else {
                        app.t("meetings-chat-copy")
                    };
                    if answer_bubble(ui, t, &message.text, Some(&label)) {
                        app.copy_text(ui.ctx(), copy_id, &message.text);
                    }
                }
                ui.add_space(space::S);
            }
            if let Some(partial) = &data.answering {
                if partial.is_empty() {
                    ui.horizontal(|ui| {
                        widgets::pulse_dot(ui, t);
                        ui.label(widgets::muted(t, app.t("meetings-chat-thinking")));
                    });
                } else {
                    answer_bubble(ui, t, partial, None);
                }
            }
            if let Some(kind) = failure {
                ui.label(widgets::error_text(t, ai_failure_text(app, kind)));
            }
            ui.add_space(space::S);
        });

    ui.add_space(space::S);
    ui.horizontal(|ui| {
        ui.set_min_height(CONTROL_HEIGHT);
        // Room for the Send button, and for "Clear" once there is a conversation.
        let right = if data.messages.is_empty() || data.compact {
            160.0
        } else {
            370.0
        };
        let input = ui.add(
            TextEdit::singleline(&mut cb.question)
                .id(Id::unique(("chat-question", data.scope)))
                .hint_text(data.hint.as_str())
                .desired_width((ui.available_width() - right).max(160.0))
                .min_size(vec2(0.0, CONTROL_HEIGHT))
                .margin(Margin::symmetric(space::M as i8, space::M as i8)),
        );
        if std::mem::take(&mut cb.focus) {
            input.request_focus();
        }
        let enter = input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let can_send = !busy && !cb.question.trim().is_empty();
        if data.answering.is_some() {
            if ui
                .add(
                    widgets::secondary_button(t, &app.t("meetings-chat-stop"))
                        .icon(crate::icons::Icon::Stop),
                )
                .clicked()
            {
                app.send(Command::CancelAi);
            }
        } else if ui
            .add_enabled(
                can_send,
                widgets::primary_button(t, &app.t("meetings-chat-send"))
                    .icon(crate::icons::Icon::Send),
            )
            .clicked()
            || (enter && can_send)
        {
            send = Some(std::mem::take(&mut cb.question));
            cb.focus = true;
        }
        if !data.messages.is_empty()
            && !data.compact
            && ui
                .add_enabled(
                    !busy,
                    widgets::ghost_button(t, &app.t("meetings-chat-clear"))
                        .icon(crate::icons::Icon::Trash),
                )
                .clicked()
        {
            cb.confirm_clear = true;
        }
    });

    if let Some(question) = send.filter(|q| !q.trim().is_empty()) {
        cb.requested = true;
        event = Some(ChatEvent::Send(question));
    }

    if cb.confirm_clear {
        let text = widgets::ConfirmText {
            title: &app.t("meetings-chat-clear-title"),
            body: &data.clear_body,
            confirm: &app.t("meetings-chat-clear"),
            cancel: &app.t("common-cancel"),
        };
        if let Some(confirmed) =
            widgets::confirm_modal(ui.ctx(), t, Id::unique(("chat-clear", data.scope)), &text)
        {
            cb.confirm_clear = false;
            if confirmed {
                event = Some(ChatEvent::Clear);
            }
        }
    }
    event
}

/// The user's question: a lilac bubble on the right.
fn user_bubble(ui: &mut Ui, t: &Tokens, text: &str) {
    let max = ui.available_width() * 0.75;
    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
        egui::Frame::new()
            .fill(t.lilac)
            .corner_radius(18)
            .inner_margin(Margin::symmetric(space::L as i8, space::M as i8))
            .show(ui, |ui| {
                ui.set_max_width(max);
                ui.label(RichText::new(text.trim()).size(size::BODY).color(t.ink));
            });
    });
}

/// An AI answer: a card with the rendered Markdown. Returns true when "Copy" was clicked.
fn answer_bubble(ui: &mut Ui, t: &Tokens, text: &str, copy_label: Option<&str>) -> bool {
    let mut copy = false;
    let max = ui.available_width() * 0.9;
    widgets::card_frame(t, t.surface).show(ui, |ui| {
        ui.set_max_width(max);
        ui.vertical(|ui| {
            markdown::show(ui, t, text);
            if let Some(label) = copy_label {
                ui.add_space(space::XS);
                copy = ui
                    .add(
                        widgets::ghost_button(t, label)
                            .small()
                            .icon(crate::icons::Icon::Copy),
                    )
                    .clicked();
            }
        });
    });
    copy
}
