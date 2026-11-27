//! Reusable widgets. Colours and sizes come from `theme`.

use egui::{
    Align, Align2, Button, Context, FontId, Frame, Id, Layout, Margin, Modal, Response, RichText,
    Role, Sense, Stroke, Ui, UiBuilder, WidgetInfo, vec2,
};

use crate::theme::{self, CONTROL_HEIGHT, Tokens, radius, size, space};

pub fn muted(t: &Tokens, text: impl Into<String>) -> RichText {
    RichText::new(text.into()).color(t.text_muted)
}

pub fn small_muted(t: &Tokens, text: impl Into<String>) -> RichText {
    muted(t, text).size(size::SMALL)
}

pub fn error_text(t: &Tokens, text: impl Into<String>) -> RichText {
    RichText::new(text.into()).color(t.danger)
}

fn label_text(text: &str, color: egui::Color32) -> RichText {
    RichText::new(text).color(color).family(theme::medium())
}

/// Body text limited to two rows, with an ellipsis when longer.
pub fn two_lines(text: &str, color: egui::Color32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::simple_format(
        text.to_owned(),
        egui::TextFormat {
            font_id: FontId::new(size::BODY, egui::FontFamily::Proportional),
            color,
            ..Default::default()
        },
    );
    job.wrap.max_rows = 2;
    job
}

pub fn primary_button(t: &Tokens, label: &str) -> Button<'static> {
    Button::new(label_text(label, t.accent_text))
        .fill(t.accent)
        .stroke(Stroke::NONE)
        .min_size(vec2(0.0, CONTROL_HEIGHT))
}

pub fn secondary_button(t: &Tokens, label: &str) -> Button<'static> {
    Button::new(label_text(label, t.text))
        .fill(t.surface_alt)
        .stroke(Stroke::new(theme::BORDER_WIDTH, t.border))
        .min_size(vec2(0.0, CONTROL_HEIGHT))
}

pub fn danger_button(t: &Tokens, label: &str) -> Button<'static> {
    Button::new(label_text(label, t.danger))
        .fill(t.surface)
        .stroke(Stroke::new(theme::BORDER_WIDTH, t.danger))
        .min_size(vec2(0.0, CONTROL_HEIGHT))
}

/// Danger button filled, for the confirm action of a destructive dialog.
pub fn danger_filled_button(t: &Tokens, label: &str) -> Button<'static> {
    Button::new(label_text(label, t.accent_text))
        .fill(t.danger)
        .stroke(Stroke::NONE)
        .min_size(vec2(0.0, CONTROL_HEIGHT))
}

pub fn page_title(ui: &mut Ui, t: &Tokens, text: &str) {
    ui.add(egui::Label::new(
        RichText::new(text)
            .size(size::TITLE)
            .family(theme::semibold())
            .color(t.text),
    ));
}

pub fn section_header(ui: &mut Ui, t: &Tokens, text: &str) {
    ui.add_space(space::S);
    ui.add(egui::Label::new(
        RichText::new(text)
            .size(size::HEADING)
            .family(theme::semibold())
            .color(t.text),
    ));
}

/// Bordered surface with generous padding, full width.
pub fn card<R>(ui: &mut Ui, t: &Tokens, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .fill(t.surface)
        .stroke(Stroke::new(theme::BORDER_WIDTH, t.border))
        .corner_radius(radius::CARD)
        .inner_margin(Margin::same(space::L as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Centred explanation shown when a list is empty.
pub fn empty_state(ui: &mut Ui, t: &Tokens, title: &str, body: Option<&str>) {
    ui.add_space(space::XXL);
    ui.vertical_centered(|ui| {
        ui.label(
            RichText::new(title)
                .size(size::HEADING)
                .family(theme::semibold())
                .color(t.text),
        );
        if let Some(body) = body {
            ui.label(muted(t, body));
        }
    });
}

/// Sidebar entry: full-width, highlighted when selected.
pub fn nav_item(ui: &mut Ui, t: &Tokens, label: &str, selected: bool) -> Response {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), CONTROL_HEIGHT), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Tab, true, selected, label));
    if ui.is_rect_visible(rect) {
        let fill = if selected {
            t.selection()
        } else if response.hovered() {
            t.surface_alt
        } else {
            egui::Color32::TRANSPARENT
        };
        let painter = ui.painter();
        painter.rect_filled(rect, radius::CONTROL, fill);
        if response.has_focus() {
            painter.rect_stroke(
                rect,
                radius::CONTROL,
                Stroke::new(theme::BORDER_WIDTH, t.accent),
                egui::StrokeKind::Inside,
            );
        }
        let (family, color) = if selected {
            (theme::semibold(), t.accent)
        } else {
            (theme::medium(), t.text)
        };
        painter.text(
            rect.left_center() + vec2(space::M, 0.0),
            Align2::LEFT_CENTER,
            label,
            FontId::new(size::BODY, family),
            color,
        );
    }
    response
}

/// Centred content column of at most `CONTENT_MAX_WIDTH`, with a constant top padding.
pub fn content_column<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let avail = ui.available_rect_before_wrap();
    let width = theme::CONTENT_MAX_WIDTH.min((avail.width() - 2.0 * space::XL).max(0.0));
    let left = avail.center().x - width / 2.0;
    let top = avail.top() + space::XL;
    let rect = egui::Rect::from_min_max(
        egui::pos2(left, top),
        egui::pos2(left + width, avail.bottom().max(top)),
    );
    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        ui.set_width(width);
        add(ui)
    })
    .inner
}

/// Text of a confirmation dialog.
#[derive(Debug)]
pub struct ConfirmText<'a> {
    pub title: &'a str,
    pub body: &'a str,
    pub confirm: &'a str,
    pub cancel: &'a str,
}

/// Modal confirmation. `Some(true)` = confirmed, `Some(false)` = cancelled (button, Escape or
/// click outside), `None` = still open.
pub fn confirm_modal(ctx: &Context, t: &Tokens, id: Id, text: &ConfirmText<'_>) -> Option<bool> {
    let frame = Frame::new()
        .fill(t.surface)
        .stroke(Stroke::new(theme::BORDER_WIDTH, t.border))
        .corner_radius(radius::CARD)
        .inner_margin(Margin::same(space::XL as i8));
    let response = Modal::new(id).frame(frame).show(ctx, |ui| {
        ui.set_width(theme::MODAL_WIDTH);
        ui.label(
            RichText::new(text.title)
                .size(size::HEADING)
                .family(theme::semibold())
                .color(t.text),
        );
        ui.add_space(space::S);
        ui.label(RichText::new(text.body).color(t.text));
        ui.add_space(space::L);
        let mut decision = None;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.add(danger_filled_button(t, text.confirm)).clicked() {
                decision = Some(true);
            }
            if ui.add(secondary_button(t, text.cancel)).clicked() {
                decision = Some(false);
            }
        });
        decision
    });
    match response.inner {
        Some(d) => Some(d),
        None if response.should_close() => Some(false),
        None => None,
    }
}
