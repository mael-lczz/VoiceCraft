//! Reusable widgets. Colours and sizes come from `theme`.

use egui::{
    Align, Button, ComboBox, Context, FontId, Frame, Id, Layout, Margin, Modal, Response, RichText,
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
        // Long labels are cut with an ellipsis; the full text stays in the hover text and
        // the accessibility label.
        let mut job = egui::text::LayoutJob::simple_singleline(
            label.to_owned(),
            FontId::new(size::BODY, family),
            color,
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 2.0 * space::M);
        let galley = painter.layout_job(job);
        let pos = rect.left_center() + vec2(space::M, -galley.size().y / 2.0);
        let truncated = galley.elided;
        painter.galley(pos, galley, color);
        if truncated {
            return response.on_hover_text(label);
        }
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

/// Segmented control (tabs): returns the index clicked this frame.
pub fn segmented(ui: &mut Ui, t: &Tokens, labels: &[String], selected: usize) -> Option<usize> {
    let mut clicked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(space::XS, space::XS);
        for (index, label) in labels.iter().enumerate() {
            let on = index == selected;
            let (fill, color, family) = if on {
                (t.selection(), t.accent, theme::semibold())
            } else {
                (t.surface_alt, t.text, theme::medium())
            };
            let button = Button::new(RichText::new(label).color(color).family(family))
                .fill(fill)
                .stroke(Stroke::new(
                    theme::BORDER_WIDTH,
                    if on { t.accent } else { t.border },
                ))
                .min_size(vec2(0.0, CONTROL_HEIGHT));
            let response = ui.add(button);
            response.widget_info(|| WidgetInfo::selected(Role::Tab, true, on, label));
            if response.clicked() {
                clicked = Some(index);
            }
        }
    });
    clicked
}

/// Dropdown over `options`; returns the newly chosen value, if any. `label` is the
/// accessible name.
pub fn dropdown<T: PartialEq + Clone>(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    label: &str,
    current: &T,
    options: &[(T, String)],
) -> Option<T> {
    let selected_text = options
        .iter()
        .find(|(value, _)| value == current)
        .map(|(_, text)| text.clone())
        .unwrap_or_default();
    let mut chosen = None;
    let response = ComboBox::from_id_salt(id)
        .selected_text(selected_text)
        .width(ui.spacing().combo_width)
        .show_ui(ui, |ui| {
            for (value, text) in options {
                if ui.selectable_label(value == current, text).clicked() {
                    chosen = Some(value.clone());
                }
            }
        });
    response
        .response
        .widget_info(|| WidgetInfo::labeled(Role::ComboBox, true, label));
    chosen
}

/// One row of a settings form. The label sits in a fixed left column (wrapping, aligned with the
/// top of the control); the control goes in the second column at the standard control width,
/// shrinking with the window but never below `CONTROL_MIN_WIDTH`; the optional hint is shown
/// under the control. The control closure receives the id of the label for
/// `Response::labelled_by`.
pub fn form_row<R>(
    ui: &mut Ui,
    t: &Tokens,
    label: &str,
    hint: Option<&str>,
    add: impl FnOnce(&mut Ui, Id) -> R,
) -> R {
    let gap = space::L;
    let available = ui.available_width();
    let label_width = theme::FORM_LABEL_WIDTH.min((available * 0.4).max(0.0));
    let column_width = (available - label_width - gap).max(theme::CONTROL_MIN_WIDTH);
    let control_width = column_width.clamp(theme::CONTROL_MIN_WIDTH, theme::CONTROL_WIDTH);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        let label_id = ui
            .allocate_ui_with_layout(vec2(label_width, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(label_width);
                ui.spacing_mut().item_spacing.y = 0.0;
                // Centre the first line of text on the control next to it.
                let line = ui.text_style_height(&egui::TextStyle::Body);
                ui.add_space(((CONTROL_HEIGHT - line) / 2.0).max(0.0));
                ui.add(egui::Label::new(label).wrap()).id
            })
            .inner;
        ui.allocate_ui_with_layout(
            vec2(column_width, 0.0),
            Layout::top_down(Align::Min),
            |ui| {
                ui.set_width(column_width);
                let spacing = ui.spacing_mut();
                spacing.combo_width = control_width;
                spacing.text_edit_width = control_width;
                spacing.slider_width = control_width;
                spacing.item_spacing.y = space::XS;
                let result = add(ui, label_id);
                if let Some(hint) = hint {
                    ui.add(egui::Label::new(small_muted(t, hint)).wrap());
                }
                result
            },
        )
        .inner
    })
    .inner
}

/// Gap between two rows of a form or two stacked checkboxes.
pub fn row_gap(ui: &mut Ui) {
    ui.add_space(space::S);
}

/// Flat progress bar: a visible track and an accent fill, no animation.
pub fn progress_bar(ui: &mut Ui, t: &Tokens, fraction: f32) -> Response {
    let height = 8.0;
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let fraction = fraction.clamp(0.0, 1.0);
    response.widget_info(|| {
        WidgetInfo::labeled(
            Role::ProgressIndicator,
            true,
            format!("{:.0}%", fraction * 100.0),
        )
    });
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let r = egui::CornerRadius::same((height / 2.0) as u8);
        painter.rect_filled(rect, r, t.surface_alt);
        painter.rect_stroke(
            rect,
            r,
            Stroke::new(theme::BORDER_WIDTH, t.border),
            egui::StrokeKind::Inside,
        );
        if fraction > 0.0 {
            let mut fill = rect;
            fill.set_width((rect.width() * fraction).max(height));
            painter.rect_filled(fill, r, t.accent);
        }
    }
    response
}
