//! A small calendar for date fields. Dates are still typed as AAAA-LL-ZZ; the calendar button beside a field
//! fills it in. Picking a day counts as finishing an edit (see `widgets::committed`).

use chrono::{Datelike, Duration, NaiveDate};
use egui::{Response, Sense, Ui, Vec2};

use crate::buf::Buf;
use crate::dates;
use crate::i18n::tr;
use crate::icons::Glyph;
use crate::theme::tokens::{radius, size, space, text};
use crate::theme::{fonts, Palette};
use crate::widgets;

fn first_of_month(d: NaiveDate) -> NaiveDate {
    d.with_day(1).expect("day 1 exists")
}

fn next_month(d: NaiveDate) -> NaiveDate {
    first_of_month(first_of_month(d) + Duration::days(32))
}

fn previous_month(d: NaiveDate) -> NaiveDate {
    first_of_month(first_of_month(d) - Duration::days(1))
}

/// The calendar button. `current` is the date in the field (if it parses); `today` is highlighted.
/// Returns the day picked, if any.
pub fn date_button(
    ui: &mut Ui,
    p: &Palette,
    salt: impl std::hash::Hash + std::fmt::Debug,
    current: Option<NaiveDate>,
    today: NaiveDate,
) -> Option<NaiveDate> {
    let button = widgets::icon_button(ui, p, Glyph::Calendar, tr("datepicker.open"));
    let month_id = button.id.with(("calendar_month", &salt));
    calendar(ui, p, &button, month_id, current, today, None).flatten()
}

/// A day shown as a quiet value; a click opens the calendar. `clear` names the choice of no day at all.
/// `Some(None)` means that one was picked.
pub fn date_choice(
    ui: &mut Ui,
    p: &Palette,
    name: &str,
    shown: &str,
    current: Option<NaiveDate>,
    today: NaiveDate,
    clear: Option<&str>,
) -> Option<Option<NaiveDate>> {
    let button = widgets::value_button(ui, p, name, shown);
    let month_id = button.id.with("calendar_month");
    calendar(ui, p, &button, month_id, current, today, clear)
}

fn calendar(
    ui: &mut Ui,
    p: &Palette,
    button: &Response,
    month_id: egui::Id,
    current: Option<NaiveDate>,
    today: NaiveDate,
    clear: Option<&str>,
) -> Option<Option<NaiveDate>> {
    if button.clicked() {
        let start = first_of_month(current.unwrap_or(today));
        ui.data_mut(|d| d.insert_temp(month_id, start));
    }
    let mut picked = None;
    egui::Popup::from_toggle_button_response(button)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            let mut month = ui
                .data(|d| d.get_temp::<NaiveDate>(month_id))
                .unwrap_or_else(|| first_of_month(today));
            ui.spacing_mut().item_spacing = Vec2::splat(space::XS);
            ui.horizontal(|ui| {
                if widgets::icon_button(ui, p, Glyph::Back, tr("datepicker.previous")).clicked() {
                    month = previous_month(month);
                }
                ui.add_sized(
                    [size::CALENDAR_CELL * 4.0, size::CONTROL_HEIGHT],
                    egui::Label::new(
                        egui::RichText::new(dates::month_year(month))
                            .font(egui::FontId::new(text::BODY, fonts::semibold()))
                            .color(p.ink),
                    )
                    .selectable(false),
                );
                if widgets::icon_button(ui, p, Glyph::ChevronRight, tr("datepicker.next")).clicked() {
                    month = next_month(month);
                }
            });
            ui.horizontal(|ui| {
                for initial in dates::weekday_initials() {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size::CALENDAR_CELL), Sense::hover());
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        initial,
                        egui::FontId::proportional(text::SECONDARY),
                        p.muted,
                    );
                }
            });
            // Weeks start on Monday.
            let offset = month.weekday().num_days_from_monday() as i64;
            let mut day = month - Duration::days(offset);
            for _ in 0..6 {
                ui.horizontal(|ui| {
                    for _ in 0..7 {
                        if day_cell(ui, p, day, month, current, today).clicked() {
                            picked = Some(Some(day));
                            ui.close();
                        }
                        day += Duration::days(1);
                    }
                });
                if day.month() != month.month() && day > month {
                    break;
                }
            }
            ui.data_mut(|d| d.insert_temp(month_id, month));
            if let Some(label) = clear.filter(|_| current.is_some()) {
                if widgets::menu_row(ui, p, Some(Glyph::Close), label, false).clicked() {
                    picked = Some(None);
                }
            }
        });
    picked
}

fn day_cell(
    ui: &mut Ui,
    p: &Palette,
    day: NaiveDate,
    month: NaiveDate,
    current: Option<NaiveDate>,
    today: NaiveDate,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size::CALENDAR_CELL), Sense::click());
    let selected = current == Some(day);
    let in_month = day.month() == month.month();
    let painter = ui.painter();
    let corner = egui::CornerRadius::same(radius::CONTROL);
    if selected {
        painter.rect_filled(rect, corner, p.accent);
    } else if resp.hovered() {
        painter.rect_filled(rect, corner, p.sunken);
    } else if day == today {
        painter.rect_stroke(
            rect,
            corner,
            egui::Stroke::new(1.0, p.hairline_strong),
            egui::StrokeKind::Inside,
        );
    }
    let color = if selected {
        p.on_accent
    } else if in_month {
        p.ink
    } else {
        p.muted
    };
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        day.day().to_string(),
        egui::FontId::proportional(text::BODY),
        color,
    );
    widgets::focus_ring(ui, p, &resp, radius::CONTROL);
    let name = dates::long_day_month(day) + &format!(" {}", day.year());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A caption, the typed field and the calendar button. Picking a day fills the field and counts as committed.
pub fn labeled_date_field(ui: &mut Ui, p: &Palette, label: &str, buf: &mut Buf, today: NaiveDate) -> Response {
    widgets::caption(ui, p, label);
    let mut picked = None;
    let mut resp = None;
    ui.horizontal(|ui| {
        let r = ui.add(
            egui::TextEdit::singleline(&mut buf.text)
                .desired_width((ui.available_width() - size::CONTROL_HEIGHT - ui.spacing().item_spacing.x).max(80.0)),
        );
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, label));
        picked = date_button(ui, p, label, dates::parse_iso(&buf.text), today);
        resp = Some(r);
    });
    let resp = resp.expect("the field was drawn");
    if let Some(day) = picked {
        buf.text = day.format("%Y-%m-%d").to_string();
        widgets::mark_committed(&resp);
    }
    resp
}

/// A single-line date field with a calendar button, for dialogs that keep the date as text.
pub fn dialog_date_field(ui: &mut Ui, p: &Palette, value: &mut String, hint: &str, today: NaiveDate) -> Response {
    let mut picked = None;
    let mut resp = None;
    ui.horizontal(|ui| {
        let r = ui.add(
            egui::TextEdit::singleline(value)
                .desired_width((ui.available_width() - size::CONTROL_HEIGHT - ui.spacing().item_spacing.x).max(80.0))
                .hint_text(hint),
        );
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, hint));
        picked = date_button(ui, p, hint, dates::parse_iso(value), today);
        resp = Some(r);
    });
    if let Some(day) = picked {
        *value = day.format("%Y-%m-%d").to_string();
    }
    resp.expect("the field was drawn")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn months_step_over_year_ends() {
        let dec = NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();
        assert_eq!(next_month(dec), NaiveDate::from_ymd_opt(2027, 1, 1).unwrap());
        let jan = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        assert_eq!(previous_month(jan), NaiveDate::from_ymd_opt(2026, 12, 1).unwrap());
    }
}
