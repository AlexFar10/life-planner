//! The "Arhivate" screen: everything that was archived, by kind. An item can be brought back or removed
//! for good; both go through the app (the removal asks first). Data is cached in `reload`.

use egui::{RichText, Ui};
use planner_core::{Engine, Error, NoteFilter, TaskFilter};

use crate::actions::{Action, ArchiveKind};
use crate::theme::tokens::{size, space, Palette};
use crate::theme::{fonts, tokens::text};
use crate::widgets::{self, ButtonKind};

use crate::i18n::tr;

/// One archived item as the list shows it.
pub struct Entry {
    pub id: String,
    pub title: String,
}

#[derive(Default)]
pub struct ArchiveView {
    ideas: Vec<Entry>,
    tasks: Vec<Entry>,
    notes: Vec<Entry>,
    trips: Vec<Entry>,
}

impl ArchiveView {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reload(&mut self, engine: &Engine) -> Result<(), Error> {
        let all = engine.list_ideas(true)?;
        // Only the top of each archived branch: restoring or deleting it covers everything below.
        self.ideas = all
            .iter()
            .filter(|i| i.archived_at.is_some())
            .filter(|i| {
                i.parent_id
                    .as_ref()
                    .is_none_or(|p| !all.iter().any(|a| &a.id == p && a.archived_at.is_some()))
            })
            .map(|i| Entry {
                id: i.id.clone(),
                title: i.title.clone(),
            })
            .collect();
        let tasks = engine.list_tasks(&TaskFilter {
            include_archived: true,
            ..Default::default()
        })?;
        self.tasks = tasks
            .into_iter()
            .filter(|t| t.archived_at.is_some())
            .map(|t| Entry {
                id: t.id,
                title: t.title,
            })
            .collect();
        let notes = engine.list_notes(&NoteFilter {
            include_archived: true,
            ..Default::default()
        })?;
        self.notes = notes
            .into_iter()
            .filter(|n| n.archived_at.is_some())
            .map(|n| Entry {
                id: n.id,
                title: n.title,
            })
            .collect();
        self.trips = engine
            .list_archived_trips()?
            .into_iter()
            .map(|t| Entry {
                id: t.id,
                title: t.title,
            })
            .collect();
        Ok(())
    }

    pub fn count(&self) -> usize {
        self.ideas.len() + self.tasks.len() + self.notes.len() + self.trips.len()
    }

    /// The title of an archived item, for the confirmation text.
    pub fn title_of(&self, kind: ArchiveKind, id: &str) -> String {
        self.entries(kind)
            .iter()
            .find(|e| e.id == id)
            .map(|e| e.title.clone())
            .unwrap_or_default()
    }

    fn entries(&self, kind: ArchiveKind) -> &[Entry] {
        match kind {
            ArchiveKind::Idea => &self.ideas,
            ArchiveKind::Task => &self.tasks,
            ArchiveKind::Note => &self.notes,
            ArchiveKind::Trip => &self.trips,
        }
    }

    pub fn ui(&self, ui: &mut Ui, p: &Palette, actions: &mut Vec<Action>) {
        widgets::card(ui, p, |ui| {
            ui.set_width(ui.available_width());
            if self.count() == 0 {
                ui.add_space(space::L);
                widgets::caption(ui, p, tr("archive.empty"));
                return;
            }
            egui::ScrollArea::vertical()
                .id_salt("archive")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for (kind, title) in [
                        (ArchiveKind::Idea, tr("tab.ideas")),
                        (ArchiveKind::Task, tr("tab.tasks")),
                        (ArchiveKind::Note, tr("tab.notes")),
                        (ArchiveKind::Trip, tr("tab.trips")),
                    ] {
                        let entries = self.entries(kind);
                        if entries.is_empty() {
                            continue;
                        }
                        ui.add_space(space::S);
                        widgets::section_title(ui, p, &format!("{title} ({})", entries.len()));
                        for entry in entries {
                            row(ui, p, kind, entry, actions);
                        }
                        ui.add_space(space::L);
                    }
                });
        });
    }
}

fn row(ui: &mut Ui, p: &Palette, kind: ArchiveKind, entry: &Entry, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        ui.set_min_height(size::CONTROL_HEIGHT);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if widgets::button(ui, p, ButtonKind::Ghost, None, tr("archive.delete")).clicked() {
                actions.push(Action::DeleteForever(kind, entry.id.clone()));
            }
            if widgets::button(ui, p, ButtonKind::Secondary, None, tr("archive.restore")).clicked() {
                actions.push(Action::Restore(kind, entry.id.clone()));
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(&entry.title)
                            .font(egui::FontId::new(text::BODY, fonts::medium()))
                            .color(p.ink),
                    )
                    .truncate(),
                );
            });
        });
    });
}
