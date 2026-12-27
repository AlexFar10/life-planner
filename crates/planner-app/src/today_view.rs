//! The "Azi" screen: an overview. One card for each theme with what comes next, then a few numbers. Tasks are not
//! listed here (Task-uri does that); what is late is said in the title.

use chrono::{Duration, NaiveDate};
use egui::{FontId, RichText, Sense, Ui, Vec2};
use planner_core::{
    local_date, Engine, Error, IdeaColor, IdeaState, LinkKind, Source, TaskFilter, DEFAULT_IDEA_ID, STALE_AFTER_DAYS,
};

use crate::actions::Action;
use crate::app::Tab;
use crate::catalog::Catalog;
use crate::dates;
use crate::i18n::{tr, trf};
use crate::icons::Glyph;
use crate::theme::tokens::{radius, size, space, text};
use crate::theme::{fonts, Palette};
use crate::widgets;

/// The numbers look back this many days, today included.
const LOOK_BACK_DAYS: i64 = 7;

/// A theme and the step that comes next on it.
struct Card {
    theme: String,
    title: String,
    color: IdeaColor,
    /// The idea the step belongs to: the theme, or the idea below it that moved last.
    owner: String,
    step: String,
    /// Days without movement, once they are many.
    quiet: Option<i64>,
}

/// One number: how much, of what, and where it leads.
struct Stat {
    n: String,
    label: String,
    /// What it is made of, for the tooltip.
    of: Vec<String>,
    to: Action,
}

/// The next step being written on a card.
struct Writing {
    theme: String,
    owner: String,
    text: String,
    focus: bool,
}

#[derive(Default)]
pub struct TodayView {
    cards: Vec<Card>,
    /// What the last days brought.
    week: Vec<Stat>,
    /// The nearest day that matters for a trip, if there is one.
    trip: Vec<Stat>,
    due_today: usize,
    late: usize,
    writing: Option<Writing>,
}

impl TodayView {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reload(&mut self, engine: &Engine, today: NaiveDate) -> Result<(), Error> {
        self.cards = cards(engine, today)?;
        let recent = |stamp: &str| {
            let day = local_date(stamp);
            day.is_some_and(|d| d <= today && d > today - Duration::days(LOOK_BACK_DAYS))
        };
        let tasks = engine.list_tasks(&TaskFilter::default())?;
        let due = |late: bool| {
            let open = tasks.iter().filter(|t| t.done_at.is_none()).filter_map(|t| t.due_date);
            open.filter(|d| if late { *d < today } else { *d == today }).count()
        };
        (self.late, self.due_today) = (due(true), due(false));
        let done = tasks.iter().filter(|t| t.done_at.as_deref().is_some_and(recent));
        let done: Vec<String> = done.map(|t| t.title.clone()).collect();
        // The latest first.
        let mut notes = engine.list_notes(&Default::default())?;
        notes.retain(|n| recent(&n.created_at));
        notes.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        let mut added: Vec<(&str, &str, Action)> = Vec::new();
        for n in notes.iter().filter(|n| n.source == Source::Assistant) {
            added.push((&n.created_at, &n.title, Action::GoToNote(n.id.clone())));
        }
        let theirs = tasks
            .iter()
            .filter(|t| t.source == Source::Assistant && recent(&t.created_at));
        added.extend(theirs.map(|t| (t.created_at.as_str(), t.title.as_str(), Action::GoToTask(t.id.clone()))));
        added.sort_by(|a, b| b.0.cmp(a.0));

        self.week = vec![
            stat(done, tr("today.done_one"), tr("today.done_many"), Action::ShowDone),
            stat(
                notes.iter().map(|n| n.title.clone()).collect(),
                tr("today.notes_one"),
                tr("today.notes_many"),
                Action::GoToTab(Tab::Notes),
            ),
        ];
        if let Some((_, _, latest)) = added.first() {
            let of = added.iter().map(|(_, title, _)| title.to_string()).collect();
            let label = tr("today.assistant");
            self.week.push(stat(of, label, label, latest.clone()));
        }
        self.week.retain(|s| !s.of.is_empty());

        let mut trips: Vec<(NaiveDate, String, planner_core::Trip)> = Vec::new();
        for t in engine.list_trips()? {
            let deadline = t.deadline_date.map(|d| (d, t.deadline_label.clone()));
            let start = t.start_date.map(|d| (d, tr("today.trip_starts").to_string()));
            let next = deadline.into_iter().chain(start).filter(|(d, _)| *d >= today).min();
            if let Some((day, what)) = next {
                trips.push((day, what, t));
            }
        }
        let nearest = trips.into_iter().min_by_key(|(day, _, _)| *day);
        self.trip = nearest
            .into_iter()
            .map(|(day, what, t)| Stat {
                n: match (day - today).num_days() {
                    0 | 1 => dates::day_heading(day, today),
                    n => dates::days_phrase(n),
                },
                label: t.title,
                of: vec![what].into_iter().filter(|w| !w.is_empty()).collect(),
                to: Action::OpenLink(LinkKind::Trip, t.id),
            })
            .collect();
        Ok(())
    }

    /// What the title says after the day, and whether something is late.
    pub fn due_line(&self) -> Option<(String, bool)> {
        let today = match self.due_today {
            0 => None,
            1 => Some(tr("today.due_one").to_string()),
            k => Some(trf("today.due_many", &[("n", &k.to_string())])),
        };
        let late = match (self.late, today.is_some()) {
            (0, _) => None,
            (1, false) => Some(tr("today.late_one").to_string()),
            (k, false) => Some(trf("today.late_many", &[("n", &k.to_string())])),
            (1, true) => Some(tr("today.and_late_one").to_string()),
            (k, true) => Some(trf("today.and_late_many", &[("n", &k.to_string())])),
        };
        let line: Vec<String> = today.into_iter().chain(late).collect();
        (!line.is_empty()).then(|| (line.join(", "), self.late > 0))
    }

    /// What the card of a theme says about how long it was left alone.
    #[cfg(test)]
    pub fn quiet_line(&self, title: &str) -> Option<String> {
        let card = self.cards.iter().find(|c| c.title == title)?;
        card.quiet.map(quiet_line)
    }

    /// The step typed on a card and not saved yet.
    pub fn pending(&self) -> Vec<Action> {
        let typed = self.writing.iter().filter(|w| !w.text.trim().is_empty());
        typed
            .map(|w| Action::SaveNextStep(w.owner.clone(), w.text.trim().to_string()))
            .collect()
    }

    /// A next step was saved: the field that asked for it closes.
    pub fn step_saved(&mut self, idea: &str) {
        if self.writing.as_ref().is_some_and(|w| w.owner == idea) {
            self.writing = None;
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, p: &Palette, actions: &mut Vec<Action>) {
        egui::ScrollArea::vertical()
            .id_salt("today")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if self.cards.is_empty() {
                    widgets::empty_detail(ui, p, tr("today.no_themes"));
                }
                self.grid(ui, p, actions);
                ui.add_space(space::XL);
                self.numbers(ui, p, actions);
            });
    }

    fn grid(&mut self, ui: &mut Ui, p: &Palette, actions: &mut Vec<Action>) {
        let avail = ui.available_width();
        // Two in a row; three once there are many and room for them.
        let columns = match self.cards.len() {
            _ if avail < 2.0 * size::THEME_CARD_MIN => 1,
            n if n > 4 && avail >= 3.0 * size::THEME_CARD_MIN => 3,
            _ => 2,
        };
        let width = (avail - space::L * (columns as f32 - 1.0)) / columns as f32;
        ui.spacing_mut().item_spacing = Vec2::splat(space::L);
        for row in self.cards.chunks(columns) {
            // One left alone at the end takes the whole row.
            let width = if row.len() == 1 { avail } else { width };
            ui.horizontal(|ui| {
                for card in row {
                    theme_card(ui, p, card, width, &mut self.writing, actions);
                }
            });
        }
    }

    /// The last days on the left, the next trip after them; each under its own few words.
    fn numbers(&self, ui: &mut Ui, p: &Palette, actions: &mut Vec<Action>) {
        let week = trf("today.last_days", &[("n", &LOOK_BACK_DAYS.to_string())]);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(space::XL * 2.0, space::L);
            for (title, stats) in [(week.as_str(), &self.week), (tr("today.ahead"), &self.trip)] {
                if stats.is_empty() {
                    continue;
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = space::XS;
                    widgets::section_title(ui, p, title);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = space::XL + space::S;
                        for s in stats {
                            number(ui, p, s, actions);
                        }
                    });
                });
            }
        });
    }
}

fn quiet_line(days: i64) -> String {
    trf("today.quiet", &[("d", &dates::days_phrase(days))])
}

fn stat(of: Vec<String>, one: &str, many: &str, to: Action) -> Stat {
    Stat {
        n: of.len().to_string(),
        label: if of.len() == 1 { one } else { many }.to_string(),
        of,
        to,
    }
}

/// Active themes, the one that moved last first. A theme without a step of its own shows the one of the idea below
/// it that moved last.
fn cards(engine: &Engine, today: NaiveDate) -> Result<Vec<Card>, Error> {
    let catalog = Catalog::from_ideas(engine.list_ideas(false)?);
    let mut ideas: Vec<_> = catalog.ideas.iter().filter(|i| i.state == IdeaState::Active).collect();
    ideas.sort_by(|a, b| b.last_move_at.cmp(&a.last_move_at));
    let mut cards = Vec::new();
    for theme in ideas.iter().filter(|i| i.parent_id.is_none()) {
        let below = ideas
            .iter()
            .filter(|i| catalog.theme(&i.id).is_some_and(|t| t.id == theme.id));
        let owner = std::iter::once(theme).chain(below).find(|i| !i.next_step.is_empty());
        let days = local_date(&theme.last_move_at).map_or(0, |d| (today - d).num_days());
        cards.push(Card {
            theme: theme.id.clone(),
            title: theme.title.clone(),
            color: theme.color.unwrap_or(IdeaColor::Gray),
            owner: owner.unwrap_or(theme).id.clone(),
            step: owner.map(|i| i.next_step.clone()).unwrap_or_default(),
            quiet: (days >= STALE_AFTER_DAYS && theme.id != DEFAULT_IDEA_ID).then_some(days),
        });
    }
    // The general idea only gathers loose tasks: without a step it has nothing to say beside other themes.
    if cards.len() > 1 {
        cards.retain(|c| c.theme != DEFAULT_IDEA_ID || !c.step.is_empty());
    }
    Ok(cards)
}

/// The name of the theme and its next step; the circle says the step is done and asks for the one after it.
fn theme_card(
    ui: &mut Ui,
    p: &Palette,
    card: &Card,
    width: f32,
    writing: &mut Option<Writing>,
    actions: &mut Vec<Action>,
) {
    let label = p.label(card.color);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, size::THEME_CARD), Sense::click());
    // What stands inside must not move the card after it.
    let inside = egui::UiBuilder::new().id_salt(&card.theme).max_rect(rect);
    let ui = &mut ui.new_child(inside);
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(radius::CARD), label.soft);
    let inner = rect.shrink(space::XL);
    let mark = egui::Rect::from_center_size(
        egui::pos2(inner.right() - size::ICON / 2.0, inner.top() + size::ICON / 2.0),
        Vec2::splat(size::CHECKBOX + 2.0 * space::XS),
    );
    // The top line: the name, then how long nothing happened.
    let small = FontId::new(text::BODY, fonts::semibold());
    let mut right = mark.left() - space::L;
    if let Some(days) = card.quiet {
        let font = FontId::new(text::SECONDARY, fonts::medium());
        let galley = ui.painter().layout_no_wrap(quiet_line(days), font, p.warn_ink);
        right -= galley.size().x;
        let at = egui::pos2(right, mark.center().y - galley.size().y / 2.0);
        ui.painter().galley(at, galley, p.warn_ink);
        right -= space::L;
    }
    let name = widgets::fit_text(ui.painter(), &card.title, small, label.ink, right - inner.left(), 1);
    let at = egui::pos2(inner.left(), mark.center().y - name.size().y / 2.0);
    ui.painter().galley(at, name, label.ink);

    widgets::focus_ring(ui, p, &resp, radius::CARD);
    resp.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::Button, true, &card.title);
        info.current_text_value = Some(card.step.clone());
        info
    });
    let open = resp.on_hover_cursor(egui::CursorIcon::PointingHand);

    if writing.as_ref().is_some_and(|w| w.theme == card.theme) {
        step_field(ui, card, inner, writing, actions);
    } else {
        let font = FontId::new(text::TITLE, fonts::display());
        let step = widgets::fit_text(ui.painter(), &card.step, font, p.ink, inner.width(), 2);
        let cut = step.elided;
        let at = egui::pos2(inner.left(), inner.bottom() - step.size().y);
        ui.painter().galley(at, step, p.ink);
        if cut {
            open.clone().on_hover_text(&card.step);
        }
        let id = open.id.with("step");
        let title = [("title", card.title.as_str())];
        let start = if card.step.is_empty() {
            let tip = trf("today.step_write", &title);
            ui.put(mark, |ui: &mut Ui| widgets::icon_button(ui, p, Glyph::Plus, &tip))
                .clicked()
        } else {
            let tip = trf("today.step_done", &title);
            let done = widgets::check_at(ui, p, mark, id, false, &tip, label.ink);
            let done = done.on_hover_text(&tip).clicked();
            if done {
                actions.push(Action::FinishStep(card.owner.clone()));
            }
            done
        };
        if start {
            *writing = Some(Writing {
                theme: card.theme.clone(),
                owner: card.owner.clone(),
                text: String::new(),
                focus: true,
            });
            return;
        }
    }
    if open.clicked() {
        actions.push(Action::GoToIdea(card.theme.clone()));
    }
}

fn step_field(ui: &mut Ui, card: &Card, inner: egui::Rect, writing: &mut Option<Writing>, actions: &mut Vec<Action>) {
    let Some(w) = writing else { return };
    let line = egui::Rect::from_min_max(
        egui::pos2(inner.left(), inner.bottom() - size::CONTROL_HEIGHT),
        inner.right_bottom(),
    );
    let resp = ui.put(
        line,
        egui::TextEdit::singleline(&mut w.text)
            .id(egui::Id::NULL.with("next_step_field"))
            .hint_text(tr("today.step_hint")),
    );
    let name = trf("today.step_write", &[("title", &card.title)]);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, &name));
    if std::mem::take(&mut w.focus) {
        resp.request_focus();
        return;
    }
    if resp.lost_focus() {
        let step = w.text.trim().to_string();
        if !step.is_empty() && !ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            actions.push(Action::SaveNextStep(w.owner.clone(), step));
        }
        *writing = None;
    }
}

/// A big number over a few words; it leads to what it counts.
fn number(ui: &mut Ui, p: &Palette, s: &Stat, actions: &mut Vec<Action>) {
    let out = ui.scope(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let n = RichText::new(&s.n).font(FontId::new(text::TITLE, fonts::display()));
            ui.add(egui::Label::new(n.color(p.ink)).selectable(false));
            ui.add(egui::Label::new(RichText::new(&s.label).size(text::BODY).color(p.muted)).selectable(false));
        });
    });
    let resp = ui.interact(
        out.response.rect,
        out.response.id.with(("stat", &s.label)),
        Sense::click(),
    );
    widgets::focus_ring(ui, p, &resp, radius::CONTROL);
    let name = format!("{} {}", s.n, s.label);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let resp = if s.of.is_empty() {
        resp
    } else {
        resp.on_hover_text(s.of.join("\n"))
    };
    if resp.clicked() {
        actions.push(s.to.clone());
    }
}
