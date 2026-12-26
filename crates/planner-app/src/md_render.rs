//! Draws parsed Markdown (see `markdown.rs`): headings, lists, quotes, code, rules and tables. Used by the note
//! preview and by trip notes.

use egui::{FontId, Sense, Ui};
use planner_core::NoteLink;

use crate::actions::Action;
use crate::i18n::tr;
use crate::markdown::{self, Block, Inline, Table};
use crate::theme::tokens::{radius, space, text};
use crate::theme::{fonts, Palette};
use crate::widgets::{self, Tone};

/// Draws the blocks one under the other. `links` are the note's links for `[[...]]`; `None` (a trip)
/// leaves `[[...]]` as plain text.
pub fn render(ui: &mut Ui, p: &Palette, blocks: &[Block], links: Option<&[NoteLink]>, actions: &mut Vec<Action>) {
    let mut table_n = 0;
    for block in blocks {
        match block {
            Block::Blank => ui.add_space(space::S),
            Block::Heading(level, parts) => {
                let size = match level {
                    1 => text::SCREEN_TITLE,
                    2 => text::TITLE,
                    _ => text::BODY + 1.0,
                };
                inline_row(ui, p, links, parts, Some(size), actions);
            }
            Block::Bullet(depth, parts) => {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(space::L * (1.0 + f32::from(*depth)));
                    widgets::static_label(ui, "•  ", FontId::proportional(text::BODY), p.accent);
                    inline_parts(ui, p, links, parts, None, actions);
                });
            }
            Block::Numbered(n, parts) => {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(space::L);
                    widgets::static_label(ui, &format!("{n}.  "), FontId::proportional(text::BODY), p.accent_ink);
                    inline_parts(ui, p, links, parts, None, actions);
                });
            }
            Block::Quote(parts) => {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(space::S);
                    let (bar, _) = ui.allocate_exact_size(egui::vec2(3.0, text::BODY + 4.0), Sense::hover());
                    ui.painter().rect_filled(bar, 1.5, p.hairline_strong);
                    ui.add_space(space::S);
                    inline_parts(ui, p, links, parts, None, actions);
                });
            }
            Block::Code(lines) => {
                egui::Frame::new()
                    .fill(p.sunken)
                    .corner_radius(egui::CornerRadius::same(radius::CONTROL))
                    .inner_margin(egui::Margin::same(space::S as i8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        for line in lines {
                            let shown = if line.is_empty() { " " } else { line.as_str() };
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(shown)
                                        .font(FontId::monospace(text::SECONDARY))
                                        .color(p.ink),
                                )
                                .selectable(false),
                            );
                        }
                    });
            }
            Block::Rule => {
                let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), space::S), Sense::hover());
                ui.painter()
                    .hline(rect.x_range(), rect.center().y, egui::Stroke::new(1.0, p.hairline));
            }
            Block::Table(table) => {
                table_view(ui, p, table, ui.unique_id().with(("md_table", table_n)), links, actions);
                table_n += 1;
            }
            Block::Paragraph(parts) => inline_row(ui, p, links, parts, None, actions),
        }
    }
}

/// A table: a thin frame, a bold header, columns aligned as the second line asked.
fn table_view(
    ui: &mut Ui,
    p: &Palette,
    table: &Table,
    id: egui::Id,
    links: Option<&[NoteLink]>,
    actions: &mut Vec<Action>,
) {
    egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, p.hairline))
        .corner_radius(egui::CornerRadius::same(radius::CONTROL))
        .inner_margin(egui::Margin::same(space::XS as i8))
        .show(ui, |ui| {
            egui::ScrollArea::horizontal()
                .id_salt(id.with("scroll"))
                .auto_shrink([true, true])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(space::L, space::XS);
                    egui::Grid::new(id).num_columns(table.header.len()).show(ui, |ui| {
                        let cell = |ui: &mut Ui, parts: &[Inline], head: bool, actions: &mut Vec<Action>| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 0.0;
                                if head {
                                    let bold: Vec<Inline> = parts.iter().map(as_bold).collect();
                                    inline_parts(ui, p, links, &bold, None, actions);
                                } else {
                                    inline_parts(ui, p, links, parts, None, actions);
                                }
                            });
                        };
                        for head in &table.header {
                            cell(ui, head, true, actions);
                        }
                        ui.end_row();
                        for row in &table.rows {
                            for parts in row {
                                cell(ui, parts, false, actions);
                            }
                            ui.end_row();
                        }
                    });
                });
        });
    ui.add_space(space::S);
}

fn as_bold(part: &Inline) -> Inline {
    match part {
        Inline::Text { text, italic, code, .. } => Inline::Text {
            text: text.clone(),
            bold: true,
            italic: *italic,
            code: *code,
        },
        other => other.clone(),
    }
}

fn inline_row(
    ui: &mut Ui,
    p: &Palette,
    links: Option<&[NoteLink]>,
    parts: &[Inline],
    heading: Option<f32>,
    actions: &mut Vec<Action>,
) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        inline_parts(ui, p, links, parts, heading, actions);
    });
}

pub fn inline_parts(
    ui: &mut Ui,
    p: &Palette,
    links: Option<&[NoteLink]>,
    parts: &[Inline],
    heading: Option<f32>,
    actions: &mut Vec<Action>,
) {
    let font_size = heading.unwrap_or(text::BODY);
    for part in parts {
        match part {
            Inline::Text {
                text: t,
                bold,
                italic,
                code,
            } => {
                let mut rich = egui::RichText::new(t).color(p.ink);
                rich = if heading.is_some() || *bold {
                    rich.font(FontId::new(
                        font_size,
                        if heading.is_some() {
                            fonts::display()
                        } else {
                            fonts::semibold()
                        },
                    ))
                } else if *code {
                    rich.font(FontId::monospace(font_size - 1.0)).background_color(p.sunken)
                } else {
                    rich.font(FontId::proportional(font_size))
                };
                if *italic {
                    rich = rich.italics();
                }
                ui.add(egui::Label::new(rich).selectable(false));
            }
            Inline::Link { text: label, url } => {
                let rich = egui::RichText::new(label)
                    .font(FontId::proportional(font_size))
                    .color(p.accent_ink)
                    .underline();
                let resp = ui.add(egui::Label::new(rich).sense(Sense::click()).selectable(false));
                if markdown::is_web_url(url) {
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        actions.push(Action::OpenUrl(url.clone()));
                    }
                } else {
                    resp.on_hover_text(tr("notes.link_not_web"));
                }
            }
            Inline::Wiki(title) => {
                let wanted = title.trim().to_lowercase();
                let target = links.unwrap_or_default().iter().find(|l| {
                    l.target_title
                        .as_deref()
                        .is_some_and(|t| t.trim().to_lowercase() == wanted)
                });
                match (target, links) {
                    (_, None) => {
                        widgets::static_label(ui, &format!("[[{title}]]"), FontId::proportional(font_size), p.ink)
                    }
                    (Some(l), _) => {
                        if widgets::pill(ui, p, Tone::Link, title, true).clicked() {
                            actions.push(Action::OpenLink(l.target_kind, l.target_id.clone()));
                        }
                    }
                    (None, Some(_)) => {
                        widgets::pill(ui, p, Tone::Warn, title, false).on_hover_text(tr("notes.wiki_missing"));
                    }
                }
            }
        }
    }
}
