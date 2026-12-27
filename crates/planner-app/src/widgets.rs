//! Shared widgets. Every interactive one is keyboard reachable, shows the focus ring and has an accessible name.

use egui::{CornerRadius, FontId, Frame, Margin, Response, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo};

use crate::actions::Action;
use crate::catalog::Catalog;
use crate::i18n::tr;
use crate::icons::{self, Glyph};
use crate::theme::tokens::{radius, size, space, text};
use crate::theme::{fonts, Palette};

/// The visible focus ring, drawn around any focused custom widget.
pub fn focus_ring(ui: &Ui, p: &Palette, resp: &Response, corner: u8) {
    if resp.has_focus() {
        ui.painter().rect_stroke(
            resp.rect.expand(size::FOCUS_RING),
            CornerRadius::same(corner + 2),
            Stroke::new(size::FOCUS_RING, p.accent),
            StrokeKind::Middle,
        );
    }
}

fn name(resp: &Response, kind: Role, enabled: bool, label: &str) {
    resp.widget_info(|| WidgetInfo::labeled(kind, enabled, label));
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Ghost,
}

/// A text button, optionally with a leading icon. Exactly one `Primary` per view.
pub fn button(ui: &mut Ui, p: &Palette, kind: ButtonKind, icon: Option<Glyph>, label: &str) -> Response {
    let font = FontId::new(text::BODY, fonts::medium());
    let (fg, fill, stroke) = match kind {
        ButtonKind::Primary => (p.on_accent, p.accent, p.accent),
        ButtonKind::Secondary => (p.ink, p.surface, p.edge),
        ButtonKind::Ghost => (p.ink_2, egui::Color32::TRANSPARENT, egui::Color32::TRANSPARENT),
    };
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, fg);
    let icon_w = if icon.is_some() { size::ICON + space::S } else { 0.0 };
    let width = galley.size().x + icon_w + 2.0 * space::S;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, size::CONTROL_HEIGHT), Sense::click());
    let enabled = ui.is_enabled();
    let fill = match (kind, resp.hovered() && enabled) {
        (ButtonKind::Primary, true) => p.accent_hover,
        (ButtonKind::Ghost, true) => p.sunken,
        (ButtonKind::Secondary, true) => p.sunken,
        _ => fill,
    };
    let painter = ui.painter();
    let r = CornerRadius::same(radius::PILL);
    painter.rect_filled(rect, r, fill);
    if stroke != egui::Color32::TRANSPARENT {
        painter.rect_stroke(rect, r, Stroke::new(1.0, stroke), StrokeKind::Inside);
    }
    let mut x = rect.left() + space::S;
    if let Some(glyph) = icon {
        icons::paint(
            painter,
            egui::pos2(x + size::ICON / 2.0, rect.center().y),
            size::ICON,
            glyph,
            fg,
        );
        x += size::ICON + space::S;
    }
    painter.galley(egui::pos2(x, rect.center().y - galley.size().y / 2.0), galley, fg);
    if !enabled {
        painter.rect_filled(rect, r, p.canvas.gamma_multiply(0.55));
    }
    focus_ring(ui, p, &resp, radius::PILL);
    name(&resp, Role::Button, enabled, label);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A square icon-only button. It always has a tooltip, which is also its accessible name.
pub fn icon_button(ui: &mut Ui, p: &Palette, glyph: Glyph, tooltip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size::CONTROL_HEIGHT), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(radius::CONTROL), p.sunken);
    }
    icons::paint(ui.painter(), rect.center(), size::ICON, glyph, p.ink_2);
    focus_ring(ui, p, &resp, radius::CONTROL);
    name(&resp, Role::Button, ui.is_enabled(), tooltip);
    resp.on_hover_text(tooltip)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A round "+" in the color of a theme.
pub fn plus_button(ui: &mut Ui, p: &Palette, color: egui::Color32, tooltip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size::CONTROL_HEIGHT), Sense::click());
    ui.painter().circle_filled(rect.center(), rect.width() / 2.0, color);
    icons::paint(ui.painter(), rect.center(), size::ICON, Glyph::Plus, p.canvas);
    focus_ring(ui, p, &resp, radius::PILL);
    name(&resp, Role::Button, ui.is_enabled(), tooltip);
    resp.on_hover_text(tooltip)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Words of a page title that lead somewhere, cut at `max_w`.
pub fn title_link(ui: &mut Ui, p: &Palette, label: &str, font: FontId, color: egui::Color32, max_w: f32) -> Response {
    let galley = fit_text(ui.painter(), label, font, color, max_w, 1);
    let (rect, resp) = ui.allocate_exact_size(galley.size(), Sense::click());
    if resp.hovered() {
        ui.painter()
            .hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, color));
    }
    ui.painter().galley(rect.min, galley, color);
    focus_ring(ui, p, &resp, radius::CONTROL);
    name(&resp, Role::Button, ui.is_enabled(), label);
    resp.on_hover_text(label)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// "+ Task" as a quiet line in the color of a theme. `name_` says where it adds.
pub fn plus_line(ui: &mut Ui, p: &Palette, color: egui::Color32, label: &str, name_: &str) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), FontId::new(text::BODY, fonts::medium()), color);
    let width = size::ICON + space::S + galley.size().x;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, size::CONTROL_HEIGHT), Sense::click());
    let icon = icons::left_center(rect, size::ICON, 0.0);
    icons::paint(ui.painter(), icon, size::ICON, Glyph::Plus, color);
    let at = egui::pos2(
        rect.left() + size::ICON + space::S,
        rect.center().y - galley.size().y / 2.0,
    );
    if resp.hovered() {
        let y = at.y + galley.size().y;
        ui.painter()
            .hline(at.x..=at.x + galley.size().x, y, Stroke::new(1.0, color));
    }
    ui.painter().galley(at, galley, color);
    focus_ring(ui, p, &resp, radius::CONTROL);
    name(&resp, Role::Button, ui.is_enabled(), name_);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// What a list shows by label: "all", then the labels, side by side when they fit and as a drop-down when not.
/// Nothing at all while there are no labels.
pub fn label_filter(ui: &mut Ui, p: &Palette, salt: &str, labels: &[String], filter: &mut Option<String>) {
    if labels.is_empty() {
        return;
    }
    let mut names = vec![tr("notes.filter_all")];
    names.extend(labels.iter().map(String::as_str));
    let current = filter.as_ref().and_then(|f| labels.iter().position(|l| l == f));
    let current = current.map_or(0, |n| n + 1);
    let needed: f32 = names.iter().map(|n| pill_width(ui.painter(), n) + space::XS).sum();
    let picked = if needed <= ui.available_width() {
        segmented(ui, p, &names, current)
    } else {
        choice(ui, p, salt, tr("common.show"), &names, current)
    };
    if let Some(n) = picked {
        *filter = n.checked_sub(1).map(|n| labels[n].clone());
    }
}

/// A text button in the color of a theme: the way to an idea.
pub fn label_button(ui: &mut Ui, p: &Palette, color: egui::Color32, label: &str) -> Response {
    let font = FontId::new(text::BODY, fonts::semibold());
    let galley = fit_text(ui.painter(), label, font, color, ui.available_width(), 1);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(galley.size().x, size::CONTROL_HEIGHT), Sense::click());
    let at = egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0);
    if resp.hovered() {
        let y = at.y + galley.size().y;
        ui.painter().hline(rect.x_range(), y, Stroke::new(1.0, color));
    }
    ui.painter().galley(at, galley, color);
    focus_ring(ui, p, &resp, radius::CONTROL);
    name(&resp, Role::Button, ui.is_enabled(), label);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// One line of a menu: an icon (or a tick for the current choice) and a label.
pub fn menu_row(ui: &mut Ui, p: &Palette, icon: Option<Glyph>, label: &str, current: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(size::MENU_WIDTH, size::CONTROL_HEIGHT), Sense::click());
    if resp.hovered() || resp.has_focus() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(radius::CONTROL), p.sunken);
    }
    let glyph = if current { Some(Glyph::Check) } else { icon };
    if let Some(glyph) = glyph {
        let color = if current { p.accent_ink } else { p.muted };
        icons::paint(
            ui.painter(),
            icons::left_center(rect, size::ICON, space::S),
            size::ICON,
            glyph,
            color,
        );
    }
    let font = FontId::proportional(text::BODY);
    row_text(
        ui,
        rect.shrink2(Vec2::new(space::S, 0.0)),
        rect.left() + size::ICON + 2.0 * space::S,
        label,
        font,
        p.ink,
    );
    focus_ring(ui, p, &resp, radius::CONTROL);
    resp.widget_info(|| WidgetInfo::selected(Role::Button, true, current, label));
    if resp.clicked() {
        // From the keyboard too, not only by the mouse.
        ui.close();
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A menu under `anchor`; a click in it, beside it or Escape closes it.
pub fn menu(anchor: &Response, id: egui::Id, add: impl FnOnce(&mut Ui)) {
    egui::Popup::menu(anchor)
        .id(id)
        .align(egui::RectAlign::BOTTOM_END)
        .show(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            add(ui);
        });
}

/// "⋯": what is needed less often.
pub fn more_menu(ui: &mut Ui, p: &Palette, salt: &str, tooltip: &str, add: impl FnOnce(&mut Ui)) {
    let resp = icon_button(ui, p, Glyph::More, tooltip);
    menu(&resp, egui::Id::NULL.with(salt), add);
}

/// A quiet button that shows a current value and opens a list or a calendar to change it.
pub fn value_button(ui: &mut Ui, p: &Palette, name_: &str, shown: &str) -> Response {
    let font = FontId::new(text::BODY, fonts::medium());
    let galley = ui.painter().layout_no_wrap(shown.to_owned(), font, p.ink_2);
    // The words start at the left edge, in line with the text above; the hover fill reaches past them.
    let width = galley.size().x + size::ICON + 2.0 * space::S;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, size::CONTROL_HEIGHT), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(
            rect.expand2(Vec2::new(space::S, 0.0)),
            CornerRadius::same(radius::CONTROL),
            p.sunken,
        );
    }
    let text_pos = egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(text_pos, galley, p.ink_2);
    let chevron = egui::pos2(rect.right() - size::ICON / 2.0, rect.center().y);
    icons::paint(ui.painter(), chevron, size::ICON, Glyph::ChevronDown, p.muted);
    focus_ring(ui, p, &resp, radius::CONTROL);
    resp.widget_info(|| {
        let mut info = WidgetInfo::labeled(Role::ComboBox, true, name_);
        info.current_text_value = Some(shown.to_string());
        info
    });
    resp.on_hover_text(name_)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A choice among a few, shown as its current value. Returns the index picked, if any.
pub fn choice(ui: &mut Ui, p: &Palette, salt: &str, name_: &str, labels: &[&str], current: usize) -> Option<usize> {
    let resp = value_button(ui, p, name_, labels[current]);
    let mut picked = None;
    menu(&resp, egui::Id::NULL.with(salt), |ui| {
        for (n, label) in labels.iter().enumerate() {
            if menu_row(ui, p, None, label, n == current).clicked() {
                picked = Some(n);
            }
        }
    });
    picked
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// A choice that is not the current one.
    Neutral,
    /// The selected choice, inverted. The only filled tone.
    Accent,
    /// Clay text: only what is late or missing.
    Warn,
    /// Quiet text: a type, a state, a date.
    Muted,
    /// Plain outline: a link to something else (an idea, a note, a file).
    Link,
}

fn tone_colors(p: &Palette, tone: Tone) -> (egui::Color32, egui::Color32) {
    let none = egui::Color32::TRANSPARENT;
    match tone {
        Tone::Neutral | Tone::Link => (none, p.ink_2),
        Tone::Accent => (p.ink, p.canvas),
        Tone::Warn => (none, p.warn_ink),
        Tone::Muted => (none, p.muted),
    }
}

/// The outline of a pill, for tones that are drawn as an outline only.
fn tone_outline(p: &Palette, tone: Tone) -> Option<Stroke> {
    (tone == Tone::Link).then(|| Stroke::new(1.0, p.edge))
}

/// A small rounded label. With `interactive` it is a button (keyboard reachable, focus ring).
pub fn pill(ui: &mut Ui, p: &Palette, tone: Tone, label: &str, interactive: bool) -> Response {
    let (fill, fg) = tone_colors(p, tone);
    let font = FontId::new(text::SECONDARY, fonts::medium());
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, fg);
    // Plain text lines up with what is around it; only what can be clicked or is filled needs room.
    let plain = !interactive && matches!(tone, Tone::Neutral | Tone::Warn | Tone::Muted);
    let pad = if plain { 0.0 } else { space::S };
    let h = galley.size().y + 6.0;
    let sense = if interactive { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(galley.size().x + 2.0 * pad, h), sense);
    let hovered = interactive && resp.hovered();
    let corner = CornerRadius::same(radius::PILL);
    ui.painter().rect_filled(
        rect,
        corner,
        if hovered && tone != Tone::Accent {
            p.sunken
        } else {
            fill
        },
    );
    if let Some(stroke) = tone_outline(p, tone) {
        ui.painter().rect_stroke(rect, corner, stroke, StrokeKind::Inside);
    }
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, fg);
    if interactive {
        focus_ring(ui, p, &resp, radius::PILL);
        name(&resp, Role::Button, ui.is_enabled(), label);
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        name(&resp, Role::Label, true, label);
        resp
    }
}

/// A link to a note, a task or another item: underlined text, so it is never taken for a label.
pub fn text_link(ui: &mut Ui, p: &Palette, label: &str, font_size: f32) -> Response {
    let rich = egui::RichText::new(label)
        .font(FontId::proportional(font_size))
        .color(p.accent_ink)
        .underline();
    let resp = ui.add(egui::Label::new(rich).sense(Sense::click()).selectable(false));
    focus_ring(ui, p, &resp, radius::CONTROL);
    name(&resp, Role::Button, ui.is_enabled(), label);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A painted checkbox with a text label; clicking either toggles it. Returns the response (check `clicked()`).
pub fn check_box(ui: &mut Ui, p: &Palette, checked: bool, label: &str, strike: bool) -> Response {
    let font = FontId::new(text::BODY, egui::FontFamily::Proportional);
    let color = if strike { p.muted } else { p.ink };
    let avail = (ui.available_width() - size::CHECKBOX - space::S).max(60.0);
    let galley = ui.painter().layout(label.to_owned(), font, color, avail);
    let h = galley.size().y.max(size::CHECKBOX) + 6.0;
    let w = size::CHECKBOX + space::S + galley.size().x;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let box_rect = egui::Rect::from_min_size(
        egui::pos2(rect.left(), rect.center().y - size::CHECKBOX / 2.0),
        Vec2::splat(size::CHECKBOX),
    );
    let painter = ui.painter();
    paint_circle_check(painter, p, box_rect, checked, p.accent);
    let text_pos = egui::pos2(box_rect.right() + space::S, rect.center().y - galley.size().y / 2.0);
    let text_rect = egui::Rect::from_min_size(text_pos, galley.size());
    painter.galley(text_pos, galley, color);
    if strike {
        painter.hline(text_rect.x_range(), text_rect.center().y, Stroke::new(1.0, p.muted));
    }
    focus_ring(ui, p, &resp, size::CHECKBOX as u8 / 2);
    resp.widget_info(|| WidgetInfo::selected(Role::CheckBox, ui.is_enabled(), checked, label));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// What one list row shows. The same row is used on every screen.
#[derive(Default)]
pub struct ItemRow<'a> {
    pub title: &'a str,
    /// The start of the small line, in the color of its theme (an idea's name).
    pub label: Option<(&'a str, egui::Color32)>,
    /// One small muted line under the title.
    pub meta: &'a str,
    /// At most one: what needs attention ("de verificat", overdue), else the type or state.
    pub tags: Vec<(Tone, &'a str)>,
    pub selected: bool,
    /// Room kept at the left for a check circle or a chevron the caller draws.
    pub lead: f32,
    /// Finished: the title is muted and struck through.
    pub done: bool,
}

pub struct ItemRowResponse {
    pub resp: Response,
    /// Where the caller may draw its leading widget.
    pub lead: egui::Rect,
}

/// The one row component: title on top, a muted meta line below, at most two tags right-aligned.
/// Single line each, cut with "…" and shown in full in a tooltip; fixed height.
pub fn item_row(ui: &mut Ui, p: &Palette, row: &ItemRow) -> ItemRowResponse {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::ITEM_ROW), Sense::click());
    let corner = CornerRadius::same(radius::ROW);
    if row.selected {
        ui.painter().rect_filled(rect, corner, p.selected);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, corner, p.selected.gamma_multiply(0.5));
    }
    let left = rect.left() + space::S;
    let text_left = left + row.lead;
    let anchor_y = rect.center().y;
    let lead = egui::Rect::from_center_size(
        egui::pos2(left + size::ICON / 2.0, anchor_y),
        Vec2::splat(size::CHECKBOX + 2.0 * space::XS),
    );
    // Tags from the right edge inwards; the last one sits at the very edge.
    let painter = ui.painter().with_clip_rect(rect);
    let mut x = rect.right() - space::S;
    let budget = (rect.width() * 0.45).max(60.0);
    let mut used = 0.0;
    for (tone, label) in row.tags.iter().rev() {
        let w = pill_width(&painter, label).min((budget - used).max(40.0));
        x -= w;
        paint_pill_fit(&painter, p, *tone, label, x, anchor_y, w);
        x -= space::XS;
        used += w + space::XS;
    }
    let right = if row.tags.is_empty() {
        rect.right() - space::S
    } else {
        x - space::S
    };
    let title_font = FontId::new(text::BODY, fonts::medium());
    let title_color = if row.done { p.muted } else { p.ink };
    // Title and meta form one block, centred in the row (just the title when there is no meta).
    let line = 20.0;
    let cy = rect.center().y;
    let (title_cy, meta_cy) = if row.meta.is_empty() && row.label.is_none() {
        (cy, cy)
    } else {
        (cy - line / 2.0, cy + line / 2.0)
    };
    let line_rect = |c: f32| {
        egui::Rect::from_min_max(
            egui::pos2(text_left, c - line / 2.0),
            egui::pos2(right.max(text_left), c + line / 2.0),
        )
    };
    let top = line_rect(title_cy);
    let title_w = cell_text(ui, resp.id.with("title"), top, row.title, title_font, title_color);
    if row.done {
        ui.painter().with_clip_rect(top).hline(
            text_left..=text_left + title_w,
            top.center().y,
            Stroke::new(1.0, p.muted),
        );
    }
    let font = FontId::proportional(text::SECONDARY);
    let mut rest = line_rect(meta_cy);
    if let Some((label, color)) = row.label {
        let w = cell_text(ui, resp.id.with("label"), rest, label, font.clone(), color);
        rest.min.x += w;
        if !row.meta.is_empty() {
            rest.min.x += row_text(ui, rest, rest.left(), " · ", font.clone(), p.muted);
        }
    }
    if !row.meta.is_empty() && rest.width() > space::L {
        cell_text(ui, resp.id.with("meta"), rest, row.meta, font, p.muted);
    }
    focus_ring(ui, p, &resp, radius::ROW);
    resp.widget_info(|| {
        let mut info = WidgetInfo::selected(Role::Button, true, row.selected, row.title);
        let parts = row.label.iter().map(|(l, _)| *l).chain([row.meta]);
        let parts = parts.chain(row.tags.iter().map(|(_, t)| *t));
        let summary = parts.filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ");
        info.current_text_value = Some(summary);
        info
    });
    ItemRowResponse {
        resp: resp.on_hover_cursor(egui::CursorIcon::PointingHand),
        lead,
    }
}

/// A row of one line without a ground of its own: the title, and small texts at the right edge, the last one
/// outermost.
pub fn line_row(ui: &mut Ui, p: &Palette, title: &str, side: &[(&str, egui::Color32)]) -> ItemRowResponse {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::TREE_ROW), Sense::click());
    if resp.hovered() {
        let hover = p.ink.gamma_multiply(0.06);
        ui.painter().rect_filled(rect, CornerRadius::same(radius::ROW), hover);
    }
    let left = rect.left() + space::S;
    let lead = egui::Rect::from_center_size(
        egui::pos2(left + size::ICON / 2.0, rect.center().y),
        Vec2::splat(size::CHECKBOX + 2.0 * space::XS),
    );
    let font = FontId::new(text::SECONDARY, fonts::medium());
    let mut right = rect.right() - space::S;
    let least = rect.left() + rect.width() * 0.5;
    for (label, color) in side.iter().rev() {
        let galley = fit_text(ui.painter(), label, font.clone(), *color, (right - least).max(0.0), 1);
        right -= galley.size().x;
        let at = egui::pos2(right, rect.center().y - galley.size().y / 2.0);
        ui.painter().galley(at, galley, *color);
        right -= space::L;
    }
    let x = left + size::ICON + space::S;
    let line = egui::Rect::from_min_max(egui::pos2(x, rect.top()), egui::pos2(right.max(x), rect.bottom()));
    let title_font = FontId::new(text::BODY, fonts::medium());
    cell_text(ui, resp.id.with("title"), line, title, title_font, p.ink);
    focus_ring(ui, p, &resp, radius::ROW);
    resp.widget_info(|| {
        let mut info = WidgetInfo::labeled(Role::Button, true, title);
        info.current_text_value = Some(side.iter().map(|(t, _)| *t).collect::<Vec<_>>().join(" · "));
        info
    });
    ItemRowResponse {
        resp: resp.on_hover_cursor(egui::CursorIcon::PointingHand),
        lead,
    }
}

/// A round check: a filled accent circle with a white tick when done, an empty outlined circle otherwise.
fn paint_circle_check(painter: &egui::Painter, p: &Palette, rect: egui::Rect, checked: bool, color: egui::Color32) {
    let radius = rect.width() / 2.0;
    if checked {
        painter.circle_filled(rect.center(), radius, color);
        icons::paint(painter, rect.center(), size::CHECKBOX - 6.0, Glyph::Check, p.canvas);
    } else {
        painter.circle_filled(rect.center(), radius, p.surface);
        painter.circle_stroke(rect.center(), radius - 0.75, Stroke::new(1.8, color));
    }
}

/// Which side of a "list + detail" screen a pane is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Pane {
    List,
    Detail,
}

/// Below this window width the detail replaces the list instead of sitting beside it.
pub fn is_narrow(ui: &Ui) -> bool {
    ui.ctx().content_rect().width() < size::NARROW_BELOW
}

/// Widths of the list and the detail card for a content area `avail_x` wide: 40% / 60% around one gap.
pub fn split_widths(avail_x: f32) -> (f32, f32) {
    let usable = (avail_x - space::L).max(0.0);
    (usable * 0.4, usable * 0.6)
}

/// A card that fills `outer` (the full height of the content area) and records where it was painted.
pub fn pane<R>(ui: &mut Ui, p: &Palette, outer: Vec2, role: Pane, add: impl FnOnce(&mut Ui) -> R) -> R {
    let chrome = 2.0 * space::L + 2.0;
    let out = Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1.0, p.hairline))
        .corner_radius(CornerRadius::same(radius::CARD))
        .inner_margin(Margin::same(space::L as i8))
        .show(ui, |ui| {
            ui.set_min_size(outer - Vec2::splat(chrome));
            ui.set_max_width(outer.x - chrome);
            add(ui)
        });
    let frame = ui.ctx().cumulative_frame_nr();
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::NULL.with(("pane", role)), (out.response.rect, frame)));
    out.inner
}

/// A detail card whose head is a band in the color of a theme; `band` draws the head, `body` scrolls below it.
pub fn labeled_pane<T>(
    ui: &mut Ui,
    p: &Palette,
    outer: Vec2,
    soft: egui::Color32,
    state: &mut T,
    band: impl FnOnce(&mut Ui, &mut T),
    body: impl FnOnce(&mut Ui, &mut T),
) {
    let out = Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1.0, p.hairline))
        .corner_radius(CornerRadius::same(radius::CARD))
        .show(ui, |ui| {
            ui.set_min_size(outer - Vec2::splat(2.0));
            ui.set_max_width(outer.x - 2.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            let round = CornerRadius {
                nw: radius::CARD,
                ne: radius::CARD,
                sw: 0,
                se: 0,
            };
            Frame::new()
                .fill(soft)
                .corner_radius(round)
                .inner_margin(Margin::symmetric(space::XL as i8, space::L as i8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = space::XS;
                    band(ui, state);
                });
            Frame::new()
                .inner_margin(Margin::symmetric(space::XL as i8, space::L as i8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = space::S;
                    body(ui, state);
                });
        });
    let frame = ui.ctx().cumulative_frame_nr();
    ui.ctx().data_mut(|d| {
        let id = egui::Id::NULL.with(("pane", Pane::Detail));
        d.insert_temp(id, (out.response.rect, frame));
    });
}

/// The friendly empty state of a detail card with nothing selected.
pub fn empty_detail(ui: &mut Ui, p: &Palette, hint: &str) {
    ui.add_space(space::XL);
    ui.vertical_centered(|ui| {
        caption(ui, p, hint);
    });
}

/// Where the last painted pane of this role was, and in which frame. For tests.
#[cfg(test)]
pub fn pane_probe(ctx: &egui::Context, role: Pane) -> Option<(egui::Rect, u64)> {
    ctx.data(|d| d.get_temp(egui::Id::NULL.with(("pane", role))))
}

/// A white card with a hairline border.
pub fn card<R>(ui: &mut Ui, p: &Palette, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1.0, p.hairline))
        .corner_radius(CornerRadius::same(radius::CARD))
        .inner_margin(Margin::same(space::L as i8))
        .show(ui, add)
        .inner
}

/// Section heading inside a card.
pub fn section_title(ui: &mut Ui, p: &Palette, label: &str) {
    ui.label(
        egui::RichText::new(label)
            .font(FontId::new(text::BODY, fonts::semibold()))
            .color(p.ink),
    );
}

/// A muted caption-size line.
pub fn caption(ui: &mut Ui, p: &Palette, label: &str) -> Response {
    ui.label(egui::RichText::new(label).size(text::SECONDARY).color(p.muted))
}

/// Lays `text` out in at most `rows` lines no wider than `max_w`; what does not fit ends in "…".
/// `Galley::elided` tells whether something was cut.
pub fn fit_text(
    painter: &egui::Painter,
    text: &str,
    font: FontId,
    color: egui::Color32,
    max_w: f32,
    rows: usize,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::single_section(text.to_owned(), egui::TextFormat::simple(font, color));
    job.wrap = egui::text::TextWrapping {
        max_width: max_w.max(1.0),
        max_rows: rows.max(1),
        break_anywhere: rows <= 1,
        overflow_character: Some('…'),
    };
    painter.layout_job(job)
}

/// Paints one line of text starting at `x`, vertically centred in `rect`, cut with "…" at the rect's right edge.
/// Returns the width used.
pub fn row_text(ui: &Ui, rect: egui::Rect, x: f32, label: &str, font: FontId, color: egui::Color32) -> f32 {
    let painter = ui.painter().with_clip_rect(rect);
    let galley = fit_text(&painter, label, font, color, rect.right() - x, 1);
    let w = galley.size().x;
    painter.galley(egui::pos2(x, rect.center().y - galley.size().y / 2.0), galley, color);
    w
}

/// Like [`row_text`] but gives a tooltip with the full text over `rect` when it was cut.
pub fn cell_text(ui: &mut Ui, id: egui::Id, rect: egui::Rect, label: &str, font: FontId, color: egui::Color32) -> f32 {
    let painter = ui.painter().with_clip_rect(rect);
    let galley = fit_text(&painter, label, font, color, rect.width(), 1);
    let w = galley.size().x;
    let cut = galley.elided;
    painter.galley(
        egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0),
        galley,
        color,
    );
    if cut {
        // Hover only: it must not take clicks away from the row underneath.
        ui.interact(rect, id, Sense::hover()).on_hover_text(label);
    }
    w
}

/// A row on its own card.
pub fn card_row<R>(ui: &mut Ui, p: &Palette, open: bool, add: impl FnOnce(&mut Ui) -> R) -> R {
    ground(ui, if open { p.selected } else { p.surface }, add)
}

/// A rounded ground as wide as the space there is.
pub fn ground<R>(ui: &mut Ui, fill: egui::Color32, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .fill(fill)
        .corner_radius(CornerRadius::same(radius::ROW))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            add(ui)
        })
        .inner
}

/// The block under a row opened in place, in line with the row's title.
pub fn under_row(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let left = (size::ICON + 2.0 * space::S) as i8;
    Frame::new()
        .inner_margin(Margin {
            left,
            right: space::S as i8,
            top: space::S as i8,
            bottom: space::L as i8,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = space::S;
            add(ui);
        });
}

/// One group of an open item (tasks, notes, files): its title, then its rows.
pub fn group<R>(ui: &mut Ui, title: &str, p: &Palette, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.spacing_mut().item_spacing.y = 0.0;
    ui.add_space(space::L);
    section_title(ui, p, title);
    ui.add_space(space::XS);
    add(ui)
}

/// The same checkbox placed in `rect` over an existing row (the row's own click is registered first), in the
/// color of its theme.
pub fn check_at(
    ui: &mut Ui,
    p: &Palette,
    rect: egui::Rect,
    id: egui::Id,
    checked: bool,
    label: &str,
    color: egui::Color32,
) -> Response {
    let resp = ui.interact(rect, id, Sense::click());
    let box_rect = egui::Rect::from_center_size(rect.center(), Vec2::splat(size::CHECKBOX));
    paint_circle_check(ui.painter(), p, box_rect, checked, color);
    focus_ring(ui, p, &resp, size::CHECKBOX as u8 / 2);
    resp.widget_info(|| WidgetInfo::selected(Role::CheckBox, ui.is_enabled(), checked, label));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A row of mutually exclusive choices. Returns the index clicked, if any.
pub fn segmented(ui: &mut Ui, p: &Palette, labels: &[&str], selected: usize) -> Option<usize> {
    let mut clicked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = space::XS;
        // In a right-to-left bar the pills would come out reversed.
        let mut order: Vec<usize> = (0..labels.len()).collect();
        if ui.layout().prefer_right_to_left() {
            order.reverse();
        }
        for n in order {
            let label = &labels[n];
            let tone = if n == selected { Tone::Accent } else { Tone::Neutral };
            if pill(ui, p, tone, label, true).clicked() {
                clicked = Some(n);
            }
        }
    });
    clicked
}

/// Paints a pill without taking layout space (for table cells). Returns its width.
pub fn paint_pill(
    painter: &egui::Painter,
    p: &Palette,
    tone: Tone,
    label: &str,
    left: f32,
    center_y: f32,
    clip_right: f32,
) -> f32 {
    let (fill, fg) = tone_colors(p, tone);
    let galley = painter.layout_no_wrap(label.to_owned(), FontId::new(text::SECONDARY, fonts::medium()), fg);
    let w = galley.size().x + 2.0 * space::S;
    let rect = egui::Rect::from_min_size(
        egui::pos2(left, center_y - (galley.size().y + 6.0) / 2.0),
        Vec2::new(w, galley.size().y + 6.0),
    );
    // Cut at `clip_right` instead of spilling into the next cell.
    let clip = painter.clip_rect();
    let painter = painter.with_clip_rect(egui::Rect::from_min_max(
        clip.min,
        egui::pos2(clip.max.x.min(clip_right), clip.max.y),
    ));
    painter.rect_filled(rect, CornerRadius::same(radius::PILL), fill);
    if let Some(stroke) = tone_outline(p, tone) {
        painter.rect_stroke(rect, CornerRadius::same(radius::PILL), stroke, StrokeKind::Inside);
    }
    painter.galley(rect.center() - galley.size() / 2.0, galley, fg);
    w
}

/// Single-line text that is cut at the edge instead of wrapping, and cannot be selected (so a click on the
/// row it sits in still reaches the row).
pub fn static_label(ui: &mut Ui, label: &str, font: FontId, color: egui::Color32) {
    ui.add(
        egui::Label::new(egui::RichText::new(label).font(font).color(color))
            .truncate()
            .selectable(false),
    );
}

/// Width of the idea drop-down, at most.
pub const IDEA_COMBO_WIDTH: f32 = 220.0;

/// A drop-down of ideas, shown as breadcrumbs. `exclude` hides ideas already taken. Returns true when changed.
pub fn idea_combo(
    ui: &mut Ui,
    p: &Palette,
    salt: &str,
    label: &str,
    catalog: &Catalog,
    selected: &mut Option<String>,
    exclude: &[String],
) -> bool {
    let mut changed = false;
    let shown = match selected {
        Some(id) => catalog.breadcrumb(id),
        None => label.to_string(),
    };
    let resp = egui::ComboBox::from_id_salt(salt)
        .selected_text(egui::RichText::new(shown).color(p.ink))
        .width(ui.available_width().min(IDEA_COMBO_WIDTH))
        .show_ui(ui, |ui| {
            for idea in &catalog.ideas {
                if exclude.contains(&idea.id) {
                    continue;
                }
                let indent = "    ".repeat(idea.level.depth());
                let text = format!("{indent}{}", idea.title);
                let is = selected.as_deref() == Some(idea.id.as_str());
                if ui.selectable_label(is, text).clicked() && !is {
                    *selected = Some(idea.id.clone());
                    changed = true;
                }
            }
        });
    resp.response
        .widget_info(|| WidgetInfo::labeled(Role::ComboBox, ui.is_enabled(), label));
    changed
}

/// A caption above a text field; the label is also the field's accessible name. `rows > 1` makes it multi-line.
pub fn labeled_field(ui: &mut Ui, p: &Palette, label: &str, buf: &mut crate::buf::Buf, rows: usize) -> Response {
    caption(ui, p, label);
    let edit = if rows > 1 {
        egui::TextEdit::multiline(&mut buf.text).desired_rows(rows)
    } else {
        egui::TextEdit::singleline(&mut buf.text)
    };
    let resp = ui.add(edit.desired_width(f32::INFINITY));
    resp.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, label));
    resp
}

/// True when this response just finished an edit (focus left, or Enter in a single-line field).
pub fn committed(resp: &Response) -> bool {
    let marked = resp.ctx.data_mut(|d| d.remove_temp::<bool>(resp.id)).unwrap_or(false);
    resp.lost_focus() || marked
}

/// Counts as finished editing in this frame (the calendar picked a day).
pub fn mark_committed(resp: &Response) {
    resp.ctx.data_mut(|d| d.insert_temp(resp.id, true));
}

/// A painted pill at most `max_w` wide; a longer label is cut with "…". Returns the width used.
pub fn paint_pill_fit(
    painter: &egui::Painter,
    p: &Palette,
    tone: Tone,
    label: &str,
    left: f32,
    center_y: f32,
    max_w: f32,
) -> f32 {
    let (fill, fg) = tone_colors(p, tone);
    let font = FontId::new(text::SECONDARY, fonts::medium());
    let galley = fit_text(painter, label, font, fg, (max_w - 2.0 * space::S).max(8.0), 1);
    let w = (galley.size().x + 2.0 * space::S).min(max_w);
    let rect = egui::Rect::from_min_size(
        egui::pos2(left, center_y - (galley.size().y + 6.0) / 2.0),
        Vec2::new(w, galley.size().y + 6.0),
    );
    painter.rect_filled(rect, CornerRadius::same(radius::PILL), fill);
    if let Some(stroke) = tone_outline(p, tone) {
        painter.rect_stroke(rect, CornerRadius::same(radius::PILL), stroke, StrokeKind::Inside);
    }
    painter.galley(rect.center() - galley.size() / 2.0, galley, fg);
    w
}

/// The width a pill with `label` takes when painted by [`paint_pill`].
pub fn pill_width(painter: &egui::Painter, label: &str) -> f32 {
    let galley = painter.layout_no_wrap(
        label.to_owned(),
        FontId::new(text::SECONDARY, fonts::medium()),
        egui::Color32::BLACK,
    );
    galley.size().x + 2.0 * space::S
}

/// A search box with a magnifier and a clear button, for the top bar.
pub fn search_field(ui: &mut Ui, p: &Palette, width: f32, query: &mut String, hint: &str, focus: bool) -> egui::Rect {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, size::CONTROL_HEIGHT), Sense::hover());
    let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    let edit = egui::TextEdit::singleline(query)
        .hint_text(hint)
        .desired_width(width)
        .margin(Margin::symmetric(space::S as i8 + 14, 7));
    let resp = inner.add(edit);
    if focus {
        resp.request_focus();
    }
    resp.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, hint));
    icons::paint(
        ui.painter(),
        icons::left_center(rect, 14.0, space::S),
        14.0,
        Glyph::Search,
        p.muted,
    );
    if !query.is_empty() {
        let clear = egui::Rect::from_min_size(
            egui::pos2(rect.right() - size::CONTROL_HEIGHT, rect.top()),
            Vec2::splat(size::CONTROL_HEIGHT),
        );
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(clear));
        if icon_button(&mut inner, p, Glyph::Close, tr("ideas.clear_search")).clicked() {
            query.clear();
        }
    }
    rect
}

/// The ideas an item belongs to, each in the color of its theme and leading to it.
pub fn idea_pills(ui: &mut Ui, p: &Palette, catalog: &Catalog, ideas: &[String], actions: &mut Vec<Action>) {
    for idea in ideas {
        let color = p.label(catalog.color(idea)).ink;
        if label_button(ui, p, color, &format!("{} ›", catalog.title(idea)))
            .on_hover_text(catalog.breadcrumb(idea))
            .clicked()
        {
            actions.push(Action::GoToIdea(idea.clone()));
        }
    }
}
