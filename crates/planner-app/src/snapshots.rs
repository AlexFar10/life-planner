//! Headless UI tests (egui_kittest): the main flows, plus light and dark snapshot renders for review.

use chrono::Datelike;
use chrono::NaiveDate;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use planner_core::{TaskFilter, DEFAULT_IDEA_ID};

use crate::actions::Action;
use crate::app::PlannerApp;
use crate::sample;
use crate::theme::ThemeMode;

fn today() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 11, 16).unwrap() // a Monday
}

fn build(cc: &mut eframe::CreationContext<'_>) -> PlannerApp {
    let engine = sample::open(None, today()).expect("sample data");
    PlannerApp::build(&cc.egui_ctx, engine, Some(today()), ThemeMode::System)
}

fn harness(theme: egui::Theme, size: egui::Vec2) -> Harness<'static, PlannerApp> {
    Harness::builder().with_size(size).with_theme(theme).build_eframe(build)
}

fn idea_id(h: &Harness<'static, PlannerApp>, title: &str) -> String {
    h.state()
        .ideas
        .tree
        .iter()
        .find(|i| i.title == title)
        .unwrap_or_else(|| panic!("no idea {title}"))
        .id
        .clone()
}

fn select(h: &mut Harness<'static, PlannerApp>, title: &str) {
    let id = idea_id(h, title);
    h.state_mut().apply(Action::Select(id));
    h.run_steps(3);
}

fn click(h: &mut Harness<'static, PlannerApp>, label: &str) {
    h.get_all_by_label(label)
        .next()
        .unwrap_or_else(|| panic!("no widget {label:?}"))
        .click_accesskit();
    h.run_steps(3);
}

fn type_into(h: &mut Harness<'static, PlannerApp>, label: &str, text: &str) {
    let field = h.get_by_role_and_label(egui::Role::TextInput, label);
    field.focus();
    field.type_text(text);
    h.run_steps(2);
}

fn selected_title(h: &Harness<'static, PlannerApp>) -> String {
    h.state().ideas.detail.as_ref().unwrap().idea.title.clone()
}

#[test]
fn tree_lists_the_sample_ideas_with_their_levels() {
    let h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    let tree = &h.state().ideas.tree;
    let line = |title: &str| {
        tree.iter()
            .find(|i| i.title == title)
            .map(|i| (i.level.depth(), i.state))
    };
    assert_eq!(line("Renovarea bucătăriei").unwrap().0, 0);
    assert_eq!(line("Mobilă la comandă").unwrap().0, 1);
    assert_eq!(line("Dulapuri suspendate").unwrap().0, 2);
    assert_eq!(line("Blog de călătorii").unwrap().1, planner_core::IdeaState::Paused);
    h.get_by_label("Renovarea bucătăriei");
    h.get_by_label("General");
}

#[test]
fn clicking_an_idea_shows_its_detail() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    click(&mut h, "Grădina de pe balcon");
    assert_eq!(selected_title(&h), "Grădina de pe balcon");
    let detail = h.state().ideas.detail.as_ref().unwrap();
    // The theme shows the tasks and notes of everything below it.
    assert!(!detail.notes.is_empty());
    h.get_by_label("Următorul pas:");
}

#[test]
fn completing_a_task_can_be_undone_from_the_toast() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    select(&mut h, "Renovarea bucătăriei");
    let open = |h: &Harness<'static, PlannerApp>| {
        h.state()
            .engine
            .list_tasks(&TaskFilter {
                done: Some(false),
                ..Default::default()
            })
            .unwrap()
            .len()
    };
    let before = open(&h);

    click(&mut h, "Marchează gata: Confirmă data montajului");
    assert_eq!(open(&h), before - 1);
    assert_eq!(h.state().toasts.len(), 1);

    click(&mut h, "Anulează");
    assert_eq!(open(&h), before);
    assert!(h.state().toasts.is_empty());
}

#[test]
fn archiving_asks_once_and_can_be_undone() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    let id = idea_id(&h, "Blog de călătorii");
    h.state_mut().apply(Action::Archive(id.clone()));
    h.run_steps(3);
    // Nothing happens until the dialog is confirmed.
    assert!(h.state().ideas.tree.iter().any(|i| i.id == id));
    h.get_by_label("Arhivează ideea");

    h.get_all_by_label("Arhivează").last().unwrap().click_accesskit();
    h.run_steps(3);
    assert!(!h.state().ideas.tree.iter().any(|i| i.id == id));
    assert_eq!(h.state().toasts.len(), 1);

    click(&mut h, "Anulează");
    assert!(h.state().ideas.tree.iter().any(|i| i.id == id));
}

#[test]
fn splitting_an_idea_creates_as_many_children_as_asked() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    select(&mut h, "Blog de călătorii");
    press(&mut h, tr("ideas.more"));
    click(&mut h, "Sparge în subteme");
    // With empty titles nothing is created, whatever is clicked.
    let before = h.state().ideas.tree.len();
    click(&mut h, "Creează");
    assert_eq!(h.state().ideas.tree.len(), before);
    // Two fields more: any number of children is allowed.
    click(&mut h, "încă una");
    click(&mut h, "încă una");
    for (n, title) in ["Date", "Model", "Evaluare", "Ablații", "Limite"].iter().enumerate() {
        type_into(&mut h, &format!("Titlul {}", n + 1), title);
    }
    click(&mut h, "Creează");
    assert_eq!(h.state().ideas.tree.len(), before + 5);
    h.get_by_label("Limite");
}

#[test]
fn a_topic_cannot_be_split_further() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    select(&mut h, "Dulapuri suspendate");
    press(&mut h, tr("ideas.more"));
    h.get_by_label("Leagă o notă existentă");
    assert!(h.query_by_label("Sparge în subteme").is_none());
    assert!(h.query_by_label("Sparge în subiecte").is_none());
    h.key_press(egui::Key::Escape);
    select(&mut h, "Mobilă la comandă");
    press(&mut h, tr("ideas.more"));
    h.get_by_label("Sparge în subiecte");
}

#[test]
fn search_narrows_the_tree_to_matches_and_their_parents() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    h.state_mut().ideas.query = "cherry".to_string();
    h.run_steps(3);
    // Matches and their ancestors stay; unrelated ideas leave the list.
    h.get_by_label("Roșii cherry");
    h.get_by_label("Legume");
    h.get_by_label("Grădina de pe balcon");
    assert!(h.query_by_label("Renovarea bucătăriei").is_none());

    h.state_mut().ideas.query.clear();
    h.run_steps(3);
    h.get_by_label("Renovarea bucătăriei");
}

#[test]
fn placeholder_tabs_do_not_crash() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    for tab in ["Azi", "Note", "Task-uri", "Deplasări", "Arhivate", "Idei"] {
        h.get_all_by_label(tab).next().unwrap().click_accesskit();
        h.run_steps(3);
    }
    h.get_by_label("Temă nouă");
}

#[test]
fn keyboard_focus_moves_between_widgets_and_the_focus_ring_is_drawn() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    assert!(h.ctx.memory(|m| m.focused()).is_none());
    h.key_press(egui::Key::Tab);
    h.run_steps(2);
    let first = h.ctx.memory(|m| m.focused());
    assert!(first.is_some(), "Tab focuses the first control");
    for _ in 0..5 {
        h.key_press(egui::Key::Tab);
        h.run_steps(1);
    }
    assert_ne!(h.ctx.memory(|m| m.focused()), first);
    // Enter on a focused tree row selects it, like a click.
    h.get_by_label("Grădina de pe balcon").focus();
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(selected_title(&h), "Grădina de pe balcon");
}

// ------------------------------------------------------------------------------------------ helpers

use crate::app::Tab;
use crate::i18n::tr;
use egui_kittest::kittest::NodeT;

fn go(h: &mut Harness<'static, PlannerApp>, tab: Tab) {
    h.state_mut().tab = tab;
    h.state_mut().reload_all();
    h.run_steps(3);
}

/// Replaces the content of a text field and leaves it, like a person typing and pressing Tab.
fn replace_text(h: &mut Harness<'static, PlannerApp>, label: &str, text: &str) {
    h.get_by_role_and_label(egui::Role::TextInput, label).focus();
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(1);
    if text.is_empty() {
        h.key_press(egui::Key::Backspace);
    } else {
        h.get_by_role_and_label(egui::Role::TextInput, label).type_text(text);
    }
    h.run_steps(2);
    h.key_press(egui::Key::Tab);
    h.run_steps(3);
}

fn task_named(h: &Harness<'static, PlannerApp>, title: &str) -> planner_core::Task {
    h.state()
        .tasks
        .tasks
        .iter()
        .find(|t| t.title == title)
        .unwrap_or_else(|| panic!("no task {title}"))
        .clone()
}

fn press(h: &mut Harness<'static, PlannerApp>, label: &str) {
    h.get_by_role_and_label(egui::Role::Button, label).click_accesskit();
    h.run_steps(3);
}

// ------------------------------------------------------------------------------------------ Task-uri

#[test]
fn tasks_by_day_read_like_a_diary() {
    for width in [1200.0, 700.0] {
        let mut h = harness(egui::Theme::Light, egui::vec2(width, 1100.0));
        go(&mut h, Tab::Tasks);
        let y = |label: &str| h.get_by_label(label).rect().center().y;
        let order = [
            "Întârziate",
            "Confirmă data montajului",
            "Mâine",
            "Comandă mostre de blat",
            "Joi",
            "Sâmbătă",
            "Mai târziu",
            "Golește dulapurile vechi",
            "Cândva",
            "Verifică garanția cuptorului",
        ];
        let at: Vec<f32> = order.iter().map(|l| y(l)).collect();
        // The first task of a day may stand level with its name.
        assert!(at.windows(2).all(|w| w[1] > w[0] - 12.0), "{width}: {at:?}");
        assert!(
            h.query_by_label("Azi, 16 noiembrie").is_none(),
            "a day with nothing is left out"
        );
        let late = h.get_by_role_and_label(egui::Role::Button, "Confirmă data montajului");
        assert!(late.value().unwrap().contains("2 zile"));
        assert!(h.query_by_label("Fă lista de cheltuieli").is_none());
        press(&mut h, "Arată ce e gata (1)");
        h.get_by_label("Fă lista de cheltuieli");
    }
}

#[test]
fn tasks_by_theme_stand_in_one_block_each_and_are_added_there() {
    for width in [1200.0, 700.0] {
        let mut h = harness(egui::Theme::Light, egui::vec2(width, 1100.0));
        go(&mut h, Tab::Tasks);
        press(&mut h, tr("tasks.by_theme"));
        for theme in ["Renovarea bucătăriei", "Grădina de pe balcon", "General"] {
            h.get_by_label(theme);
        }
        assert!(h.query_by_label("Blog de călătorii").is_none(), "nothing to do there");
        // A task sits in the block of the theme above its idea.
        let block = h.get_by_label("Grădina de pe balcon").rect();
        let task = h.get_by_label("Mută răsadurile afară").rect();
        assert!(task.top() > block.top() && (task.left() - block.left()).abs() < 60.0);

        press(&mut h, "Task nou la „Grădina de pe balcon”");
        for title in ["Primul", "Al doilea"] {
            h.event(egui::Event::Text(title.to_string()));
            h.run_steps(2);
            h.key_press(egui::Key::Enter);
            h.run_steps(4);
            let garden = idea_id(&h, "Grădina de pe balcon");
            assert_eq!(task_named(&h, title).idea_ids, [garden]);
        }
        // Enter with nothing typed closes the field.
        h.key_press(egui::Key::Enter);
        h.run_steps(4);
        assert!(h
            .query_by_role_and_label(egui::Role::TextInput, tr("add.hint_task"))
            .is_none());
        // A task opens and closes in its block.
        mouse_on(&mut h, "Primul");
        assert_eq!(h.state().tasks.title_text(), "Primul");
        press(&mut h, tr("tasks.close"));
        assert!(h.state().tasks.selected.is_none());
    }
}

#[test]
fn a_task_is_added_at_the_top_of_the_diary_under_the_idea_chosen() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 1000.0));
    go(&mut h, Tab::Tasks);
    h.state_mut().tasks.by_theme = true;
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::N);
    h.run_steps(4);
    let write = |h: &mut Harness<'static, PlannerApp>, title: &str| {
        h.event(egui::Event::Text(title.to_string()));
        h.run_steps(2);
        h.key_press(egui::Key::Enter);
        h.run_steps(4);
    };
    write(&mut h, "Fără idee aleasă");
    assert_eq!(task_named(&h, "Fără idee aleasă").idea_ids, [DEFAULT_IDEA_ID]);
    h.get_by_role_and_label(egui::Role::ComboBox, tr("tasks.add_under"))
        .click_accesskit();
    h.run_steps(4);
    press(&mut h, "Grădina de pe balcon > Legume");
    h.run_steps(3);
    write(&mut h, "Sub Legume");
    let oct = idea_id(&h, "Legume");
    assert_eq!(task_named(&h, "Sub Legume").idea_ids, [oct]);
}

#[test]
fn ticking_a_task_gives_an_undo_toast() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    go(&mut h, Tab::Tasks);
    h.get_by_label("Marchează gata: Confirmă data montajului")
        .click_accesskit();
    h.run_steps(3);
    assert!(task_named(&h, "Confirmă data montajului").done_at.is_some());
    h.get_by_label("Arată ce e gata (2)");
    assert_eq!(h.state().toasts.len(), 1);
    click(&mut h, "Anulează");
    assert!(task_named(&h, "Confirmă data montajului").done_at.is_none());
}

#[test]
fn an_open_task_is_changed_on_its_card() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    go(&mut h, Tab::Tasks);
    h.get_by_label("Golește dulapurile vechi").click_accesskit();
    h.run_steps(3);
    assert_eq!(h.state().tasks.title_text(), "Golește dulapurile vechi");
    let new = "Golește toate dulapurile";
    replace_text(&mut h, tr("tasks.field_title"), new);
    task_named(&h, new);
    // An emptied title is not saved.
    replace_text(&mut h, tr("tasks.field_title"), "");
    assert_eq!(h.state().tasks.title_text(), new);

    // The day is taken away from the calendar itself.
    assert!(task_named(&h, new).due_date.is_some());
    choose(&mut h, tr("tasks.field_due"), tr("tasks.no_due"));
    assert_eq!(task_named(&h, new).due_date, None);
    press(&mut h, tr("tasks.close"));
    assert!(h.state().tasks.selected.is_none());
}

/// Opens a quiet choice by its name and picks a row of its list.
fn choose(h: &mut Harness<'static, PlannerApp>, name: &str, value: &str) {
    h.get_by_role_and_label(egui::Role::ComboBox, name).click_accesskit();
    h.run_steps(4);
    h.get_by_role_and_label(egui::Role::Button, value).click_accesskit();
    h.run_steps(4);
}

#[test]
fn the_activity_window_lists_what_has_a_report_category() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    h.state_mut().apply(Action::ShowActivities);
    h.state_mut().apply(Action::LoadActivities {
        from: chrono::NaiveDate::from_ymd_opt(2000, 1, 1).unwrap(),
        to: chrono::NaiveDate::from_ymd_opt(2100, 12, 31).unwrap(),
    });
    h.run_steps(3);
    let list = &h.state().activities.list;
    let kinds: Vec<_> = list.iter().map(|a| a.kind).collect();
    assert!(kinds.contains(&planner_core::ActivityKind::Task));
    assert!(kinds.contains(&planner_core::ActivityKind::Note));
    assert!(kinds.contains(&planner_core::ActivityKind::Trip));
    h.get_by_label("Științifice");
    h.get_by_label("Restul");
    h.get_by_label("Copiază text");
}

#[test]
fn every_list_can_be_exported_to_an_xlsx_file() {
    use crate::export::ExportKind;
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    let dir = tempfile::tempdir().unwrap();
    h.state_mut().export_dir = Some(dir.path().to_path_buf());
    h.state_mut().apply(Action::ShowActivities);
    h.state_mut().apply(Action::LoadActivities {
        from: chrono::NaiveDate::from_ymd_opt(2000, 1, 1).unwrap(),
        to: chrono::NaiveDate::from_ymd_opt(2100, 12, 31).unwrap(),
    });
    for kind in [
        ExportKind::Notes,
        ExportKind::Tasks,
        ExportKind::Trips,
        ExportKind::Activities,
    ] {
        h.state_mut().apply(Action::ExportXlsx(kind));
        let file = dir.path().join(kind.file_name());
        let bytes = std::fs::read(&file).unwrap_or_else(|_| panic!("{} was not written", kind.file_name()));
        assert_eq!(&bytes[..2], b"PK", "{} is a zip", kind.file_name());
    }
    h.run_steps(3);
    assert!(!h.state().toasts.is_empty());
}

#[test]
fn a_trip_shows_and_edits_its_markdown_notes() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    go(&mut h, Tab::Trips);
    let trip = h
        .state()
        .trips
        .trips
        .iter()
        .find(|t| t.title == "Weekend la Lisabona")
        .cloned()
        .unwrap();
    h.state_mut().trips.select(Some(trip.id.clone()));
    h.run_steps(3);
    h.get_by_label_contains("Zbor direct");
    press(&mut h, "Editează");
    replace_text(&mut h, "Note de drum", "## Cazare\n- hotel lângă sală");
    let saved = h
        .state()
        .trips
        .trips
        .iter()
        .find(|t| t.id == trip.id)
        .unwrap()
        .notes
        .clone();
    assert_eq!(saved, "## Cazare\n- hotel lângă sală");
}

#[test]
fn an_idea_panel_says_how_late_a_task_is() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    select(&mut h, "Renovarea bucătăriei");
    let row = h.get_by_role_and_label(egui::Role::Button, "Confirmă data montajului");
    assert!(row.value().unwrap().contains("întârziat 2 zile"));
}

#[test]
fn a_date_is_picked_from_the_small_calendar() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    go(&mut h, Tab::Tasks);
    let task = task_named(&h, "Reînnoiește pașaportul");
    h.state_mut().tasks.select(Some(task.id.clone()));
    h.run_steps(3);
    h.get_by_role_and_label(egui::Role::ComboBox, tr("tasks.field_due"))
        .click_accesskit();
    h.run_steps(4);
    let today = h.state().today;
    let day = chrono::NaiveDate::from_ymd_opt(today.year(), today.month(), 15).unwrap();
    let label = format!("{} {}", crate::dates::long_day_month(day), day.year());
    h.get_by_label(&label).click_accesskit();
    h.run_steps(4);
    assert_eq!(task_named(&h, "Reînnoiește pașaportul").due_date, Some(day));
}

#[test]
fn a_task_gets_its_report_category_from_the_panel() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    go(&mut h, Tab::Tasks);
    let task = task_named(&h, "Reînnoiește pașaportul");
    h.state_mut().tasks.select(Some(task.id.clone()));
    h.run_steps(3);
    press(&mut h, tr("tasks.more"));
    press(&mut h, tr("report.field"));
    h.get_by_role_and_label(egui::Role::ComboBox, "Categorie pentru raport");
    h.get_by_role_and_label(egui::Role::ComboBox, "Categorie pentru raport")
        .click_accesskit();
    h.run_steps(4);
    let mobility = crate::report_view::category_label(planner_core::ReportCategory::Mobility);
    h.get_by_label(mobility).click_accesskit();
    h.run_steps(4);
    press(&mut h, "Salvează");
    h.run_steps(3);
    assert_eq!(
        task_named(&h, "Reînnoiește pașaportul").report_category,
        Some(planner_core::ReportCategory::Mobility)
    );
}

#[test]
fn a_task_keeps_at_least_one_idea_and_can_get_more() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    go(&mut h, Tab::Tasks);
    let task = task_named(&h, "Reînnoiește pașaportul");
    h.state_mut().tasks.select(Some(task.id.clone()));
    h.run_steps(3);
    assert_eq!(task.idea_ids.len(), 1);
    // Asked for anyway (say, by another caller): the Engine refuses and the app says why.
    h.state_mut().apply(Action::UnlinkTask {
        task: task.id.clone(),
        idea: task.idea_ids[0].clone(),
    });
    h.run_steps(3);
    assert_eq!(task_named(&h, "Reînnoiește pașaportul").idea_ids.len(), 1);
    assert_eq!(h.state().toasts.len(), 1);

    let idea = idea_id(&h, "Grădina de pe balcon");
    h.state_mut().apply(Action::LinkTask {
        task: task.id.clone(),
        idea,
    });
    h.run_steps(3);
    assert_eq!(task_named(&h, "Reînnoiește pașaportul").idea_ids.len(), 2);
}

#[test]
fn archiving_and_deleting_a_task_each_ask_first() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    go(&mut h, Tab::Tasks);
    let task = task_named(&h, "Verifică garanția cuptorului");
    h.state_mut().tasks.select(Some(task.id.clone()));
    h.run_steps(3);
    press(&mut h, tr("tasks.more"));
    press(&mut h, "Arhivează");
    h.get_by_label("Arhivezi task-ul?");
    assert!(
        h.state().tasks.tasks.iter().any(|t| t.id == task.id),
        "nothing happens before the answer"
    );
    h.get_all_by_label("Arhivează").last().unwrap().click_accesskit();
    h.run_steps(3);
    assert!(!h.state().tasks.tasks.iter().any(|t| t.id == task.id));

    // It is in the archive; deleting from there asks again.
    go(&mut h, Tab::Archive);
    h.get_by_label("Verifică garanția cuptorului");
    press(&mut h, "Șterge definitiv");
    h.get_by_label("Ștergi definitiv?");
    assert!(h.state().archive.count() > 0, "nothing happens before the answer");
    h.get_all_by_label("Șterge").last().unwrap().click_accesskit();
    h.run_steps(3);
    assert!(h.query_by_label("Verifică garanția cuptorului").is_none());
    assert_eq!(h.state().archive.count(), 0);
}

#[test]
fn a_restored_item_goes_back_to_its_list() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    go(&mut h, Tab::Tasks);
    let task = task_named(&h, "Verifică garanția cuptorului");
    h.state_mut().tasks.select(Some(task.id.clone()));
    h.run_steps(3);
    press(&mut h, tr("tasks.more"));
    press(&mut h, "Arhivează");
    h.get_all_by_label("Arhivează").last().unwrap().click_accesskit();
    h.run_steps(3);
    go(&mut h, Tab::Archive);
    press(&mut h, "Restaurează");
    assert_eq!(h.state().archive.count(), 0);
    assert!(h.state().tasks.tasks.iter().any(|t| t.id == task.id));
}

#[test]
fn a_code_link_opens_only_when_clicked() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    go(&mut h, Tab::Tasks);
    assert!(h.state().opened_urls.is_empty());
    let task = task_named(&h, "Comandă mostre de blat");
    h.state_mut().tasks.select(Some(task.id));
    h.run_steps(3);
    assert!(h.state().opened_urls.is_empty(), "selecting the task opens nothing");
    click(&mut h, tr("tasks.open_link"));
    assert_eq!(
        h.state().opened_urls,
        vec!["https://example.org/samples/12".to_string()]
    );
}

#[test]
fn a_task_opens_in_place_and_closes_again() {
    for width in [1200.0, 700.0] {
        let mut h = harness(egui::Theme::Light, egui::vec2(width, 800.0));
        go(&mut h, Tab::Tasks);
        let id = task_named(&h, "Confirmă data montajului").id;
        let patch = planner_core::TaskPatch {
            description: Some("Punctele 3 și 4.".to_string()),
            ..Default::default()
        };
        h.state_mut().apply(Action::UpdateTask { id: id.clone(), patch });
        h.run_steps(2);
        assert!(h.query_by_label(tr("tasks.field_description")).is_none());
        mouse_on(&mut h, "Confirmă data montajului");
        assert_eq!(h.state().tasks.selected.as_ref(), Some(&id));
        let field = h.get_by_role_and_label(egui::Role::TextInput, tr("tasks.field_description"));
        assert_eq!(field.value().as_deref(), Some("Punctele 3 și 4."));
        h.get_by_label("Mâine");
        // It is written right there.
        type_more(&mut h, tr("tasks.field_description"));
        mouse_on(&mut h, tr("tasks.close"));
        let saved = h.state().engine.get_task(&id).unwrap().description;
        assert!(saved.contains("XYZ"), "{saved}");
        assert!(h.state().tasks.selected.is_none());
        assert!(h.query_by_label(tr("tasks.field_description")).is_none());
    }
}

#[test]
fn a_task_opened_from_another_screen_is_never_hidden() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 480.0));
    go(&mut h, Tab::Tasks);
    let done = task_named(&h, "Fă lista de cheltuieli").id;
    h.state_mut().tasks.query = "nimic".to_string();
    h.state_mut().apply(Action::GoToTask(done));
    h.run_steps(30);
    let row = h.get_by_role_and_label(egui::Role::TextInput, tr("tasks.field_title"));
    assert_eq!(row.value().as_deref(), Some("Fă lista de cheltuieli"));
    assert!(row.rect().bottom() < 480.0, "scrolled into view: {:?}", row.rect());
}

// ------------------------------------------------------------------------------------------ Note

fn titles(h: &Harness<'static, PlannerApp>) -> Vec<String> {
    let v = &h.state().notes;
    v.rows().iter().map(|&n| v.notes[n].title.clone()).collect()
}

#[test]
fn today_has_a_card_for_each_active_theme_and_no_list_of_tasks() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    go(&mut h, Tab::Today);
    h.get_by_label("Luni,");
    let card = |h: &Harness<'static, PlannerApp>, theme: &str| {
        h.get_by_role_and_label(egui::Role::Button, theme)
            .value()
            .unwrap_or_default()
    };
    assert_eq!(card(&h, "Renovarea bucătăriei"), "Alege culoarea dulapurilor");
    // The step of an idea below it, when the theme has none.
    assert_eq!(card(&h, "Grădina de pe balcon"), "Cumpără ghivece mai mari");
    card(&h, "Curs de fotografie");
    // A theme left alone says for how long nothing happened, not only a number of days.
    assert_eq!(
        h.state().today_view.quiet_line("Curs de fotografie"),
        Some("neatins de 45 de zile".to_string())
    );
    for absent in ["Blog de călătorii", "General", "Confirmă data montajului"] {
        assert!(h.query_by_label(absent).is_none(), "{absent}");
    }
    assert_eq!(h.state().tasks.overdue_count(today()), 1);
    press(&mut h, tr("today.late_one"));
    assert_eq!(h.state().tab, Tab::Tasks);
}

#[test]
fn a_next_step_is_finished_on_today_and_the_one_after_it_written() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    go(&mut h, Tab::Today);
    let id = idea_id(&h, "Curs de fotografie");
    let step = |h: &Harness<'static, PlannerApp>| h.state().engine.get_idea(&id).unwrap().next_step;
    let old = step(&h);
    let tick = "Pasul e făcut la „Curs de fotografie”";
    let places = |h: &Harness<'static, PlannerApp>| {
        ["Renovarea bucătăriei", "Grădina de pe balcon"].map(|t| h.get_by_role_and_label(egui::Role::Button, t).rect())
    };
    let before = places(&h);
    mouse_on(&mut h, "Pasul e făcut la „Renovarea bucătăriei”");
    assert_eq!(places(&h), before, "the cards stay where they are");
    click(&mut h, "Anulează");
    mouse_on(&mut h, tick);
    assert_eq!(step(&h), "");
    assert_eq!(h.state().tab, Tab::Today, "the card under the circle is not opened");
    h.event(egui::Event::Text("Scrie-i lui Ion".to_string()));
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    assert_eq!(step(&h), "Scrie-i lui Ion");
    // The finished step can be brought back.
    click(&mut h, "Anulează");
    assert_eq!(step(&h), old);

    // Left without Enter, what was typed is kept; Escape gives up on it.
    mouse_on(&mut h, tick);
    h.event(egui::Event::Text("Altceva".to_string()));
    h.run_steps(2);
    mouse_on(&mut h, "Note");
    assert_eq!(step(&h), "Altceva");
    go(&mut h, Tab::Today);
    mouse_on(&mut h, tick);
    h.event(egui::Event::Text("Greșit".to_string()));
    h.run_steps(2);
    h.key_press(egui::Key::Escape);
    h.run_steps(4);
    assert_eq!(step(&h), "");
    h.get_by_label("Scrie pasul următor la „Curs de fotografie”");
}

#[test]
fn the_numbers_on_today_lead_to_what_they_count() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    go(&mut h, Tab::Today);
    let open = |h: &Harness<'static, PlannerApp>| h.state().tab;
    press(&mut h, "1 task gata");
    assert_eq!(open(&h), Tab::Tasks);
    h.get_by_label("Fă lista de cheltuieli");
    go(&mut h, Tab::Today);
    h.get_by_label("5 zile Festival de jazz la Viena");
    press(&mut h, "9 notițe noi");
    assert_eq!(open(&h), Tab::Notes);
}

#[test]
fn the_keyboard_reaches_every_screen_and_its_search() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    let keys = [
        egui::Key::Num1,
        egui::Key::Num2,
        egui::Key::Num3,
        egui::Key::Num4,
        egui::Key::Num5,
        egui::Key::Num6,
    ];
    for (key, tab) in keys.into_iter().zip(Tab::ALL) {
        h.key_press_modifiers(egui::Modifiers::COMMAND, key);
        h.run_steps(4);
        assert_eq!(h.state().tab, tab);
    }
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Comma);
    h.run_steps(4);
    assert_eq!(h.state().tab, Tab::Settings);
    go(&mut h, Tab::Tasks);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::F);
    h.run_steps(4);
    h.event(egui::Event::Text("pașaport".to_string()));
    h.run_steps(2);
    assert_eq!(h.state().tasks.query, "pașaport");
}

#[test]
fn an_idea_on_today_leads_to_its_screen() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    go(&mut h, Tab::Today);
    press(&mut h, "Curs de fotografie");
    assert_eq!(h.state().tab, Tab::Ideas);
    assert_eq!(selected_title(&h), "Curs de fotografie");
}

#[test]
fn a_link_is_attached_to_an_idea_and_a_missing_file_says_so() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    select(&mut h, "Mobilă la comandă");
    h.get_by_label_contains("Planul bucătăriei");
    h.get_by_label_contains("Măsurători.csv · lipsește");
    press(&mut h, tr("ideas.more"));
    press(&mut h, "Fișier sau link");
    h.get_by_label("Atașează un fișier sau un link");
    // An address that is not a web address cannot be saved.
    type_into(&mut h, "Adresă web (https://…)", "file:///etc/passwd");
    click(&mut h, "Salvează");
    h.get_by_label("Atașează un fișier sau un link");
    let id = idea_id(&h, "Mobilă la comandă");
    let attached = |h: &Harness<'static, PlannerApp>| {
        h.state()
            .engine
            .list_attachments(planner_core::AttachmentTarget::Idea, &id)
            .unwrap()
            .len()
    };
    assert_eq!(attached(&h), 2, "a local address is not a link");
    click(&mut h, "Renunță");
    press(&mut h, tr("ideas.more"));
    press(&mut h, "Fișier sau link");
    type_into(&mut h, "Adresă web (https://…)", "https://example.org/articol");
    click(&mut h, "Salvează");
    assert_eq!(attached(&h), 3);
    h.get_by_label_contains("example.org");
    // Removing asks first and takes only the reference.
    h.get_all_by_label("Scoate").next().unwrap().click_accesskit();
    h.run_steps(3);
    h.get_by_label("Scoți atașamentul?");
    let confirm: Vec<_> = h.get_all_by_label("Scoate").collect();
    confirm.last().unwrap().click_accesskit();
    h.run_steps(3);
    assert_eq!(attached(&h), 2);
}

#[test]
fn an_idea_shows_under_each_of_its_parents_and_parents_can_be_added_and_removed() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    go(&mut h, Tab::Ideas);
    let date = idea_id(&h, "Buget");
    let garden = idea_id(&h, "Grădina de pe balcon");
    // The sample data already put it under a second theme: two rows once everything is open.
    h.state_mut().ideas.collapsed.clear();
    h.state_mut().reload_all();
    h.run_steps(3);
    assert_eq!(
        h.state()
            .ideas
            .visible_rows_for_test()
            .iter()
            .filter(|id| **id == date)
            .count(),
        2
    );
    assert!(h.state().ideas.links.contains(&(date.clone(), garden.clone())));
    // Removing the extra parent leaves one row.
    h.state_mut().engine.unlink_idea_parent(&date, &garden).unwrap();
    h.state_mut().reload_all();
    h.run_steps(3);
    assert_eq!(
        h.state()
            .ideas
            .visible_rows_for_test()
            .iter()
            .filter(|id| **id == date)
            .count(),
        1
    );
}

#[test]
fn the_task_priority_is_set_in_the_panel_and_a_high_one_is_said_in_the_row() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    go(&mut h, Tab::Tasks);
    let id = h
        .state()
        .tasks
        .tasks
        .iter()
        .find(|t| t.done_at.is_none())
        .unwrap()
        .id
        .clone();
    h.state_mut().tasks.select(Some(id.clone()));
    h.run_steps(3);
    choose(&mut h, tr("tasks.priority_label"), tr("tasks.priority_high"));
    assert_eq!(
        h.state().engine.get_task(&id).unwrap().priority,
        planner_core::TaskPriority::High
    );
    h.state_mut().tasks.select(None);
    h.run_steps(3);
    let title = h.state().engine.get_task(&id).unwrap().title;
    let row = h.get_by_role_and_label(egui::Role::Button, &title);
    assert!(row.value().unwrap().contains(tr("tasks.meta_priority_high")));
}

// ------------------------------------------------------------------------------------------ cross-cutting

#[test]
fn every_screen_follows_a_change_made_on_another_screen() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    go(&mut h, Tab::Ideas);
    let oct = idea_id(&h, "Legume");
    h.state_mut()
        .apply(Action::SaveTitle(oct.clone(), "Legume de vară".to_string()));
    h.run_steps(3);
    // The breadcrumbs the task and article rows are drawn from are rebuilt at once.
    go(&mut h, Tab::Tasks);
    let task = task_named(&h, "Mută răsadurile afară");
    assert!(h.state().catalog.breadcrumbs(&task.idea_ids).contains("Legume de vară"));
    go(&mut h, Tab::Notes);
    assert_eq!(h.state().catalog.title(&oct), "Legume de vară");
    // A task added on Azi is on Task-uri the moment you switch.
    go(&mut h, Tab::Today);
    press(&mut h, "Task nou");
    type_into(&mut h, "Task nou (Enter îl adaugă)", "Adăugat de pe Azi");
    press(&mut h, "Salvează");
    assert!(h.state().tasks.tasks.iter().any(|t| t.title == "Adăugat de pe Azi"));
}

#[test]
fn another_program_writing_to_the_file_is_picked_up_without_losing_typing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("shared.db");
    {
        let _ = sample::open(Some(&path), today()).unwrap();
    }
    let open_path = path.clone();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1200.0, 800.0))
        .with_theme(egui::Theme::Light)
        .build_eframe(move |cc| {
            let engine = planner_core::Engine::open(&open_path).unwrap();
            PlannerApp::build(&cc.egui_ctx, engine, Some(today()), ThemeMode::System)
        });
    go(&mut h, Tab::Tasks);
    let task = task_named(&h, "Golește dulapurile vechi");
    h.state_mut().tasks.select(Some(task.id.clone()));
    h.run_steps(3);

    // The user starts retitling the task but has not left the field yet.
    let field = h.get_by_role_and_label(egui::Role::TextInput, tr("tasks.field_title"));
    field.focus();
    field.type_text(" (schiță)");
    h.run_steps(3);
    assert_eq!(h.state().tasks.title_text(), "Golește dulapurile vechi (schiță)");

    // Another program (the assistant's server, later) adds a task and changes this one's link.
    let mut other = planner_core::Engine::open(&path).unwrap();
    other
        .add_task("Adăugat din altă parte", &[DEFAULT_IDEA_ID], None, None)
        .unwrap();
    other
        .update_task(
            &task.id,
            planner_core::TaskPatch {
                code_link: Some(Some("https://example.org/x".to_string())),
                ..Default::default()
            },
        )
        .unwrap();
    assert!(h.state_mut().refresh_if_changed(), "the change is noticed");
    h.run_steps(3);
    assert!(!h.state_mut().refresh_if_changed(), "and only once");
    h.get_by_label("Adăugat din altă parte");
    assert_eq!(
        h.state().tasks.title_text(),
        "Golește dulapurile vechi (schiță)",
        "unsaved typing survives the reload"
    );
    assert_eq!(
        task_named(&h, "Golește dulapurile vechi").code_link.as_deref(),
        Some("https://example.org/x")
    );
}

#[test]
fn the_app_does_not_reload_for_its_own_writes() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    h.state_mut().apply(Action::ShowActivities);
    assert!(!h.state_mut().refresh_if_changed());
}

#[test]
fn a_subtree_folds_and_unfolds_with_its_round_button() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    // The tree starts calm: only the themes show.
    assert!(h
        .query_by_role_and_label(egui::Role::Button, "Mobilă la comandă")
        .is_none());
    h.get_by_role_and_label(egui::Role::Button, "Renovarea bucătăriei");
    press(&mut h, "Desfă: Renovarea bucătăriei");
    h.get_by_role_and_label(egui::Role::Button, "Mobilă la comandă");
    press(&mut h, "Strânge: Renovarea bucătăriei");
    assert!(h
        .query_by_role_and_label(egui::Role::Button, "Mobilă la comandă")
        .is_none());
}

#[test]
fn the_normal_state_has_no_tag_but_a_paused_idea_has() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    h.state_mut().ideas.collapsed.clear();
    h.run_steps(3);
    let value = |title: &str| {
        h.get_all_by_role_and_label(egui::Role::Button, title)
            .next()
            .unwrap()
            .accesskit_node()
            .value()
            .unwrap_or_default()
            .to_string()
    };
    assert!(!value("Dulapuri suspendate").contains("activ"));
    assert!(value("Buget").contains("în pauză"));
}

/// Opens one item on every "list + detail" screen and returns the detail card's rect and the list card's rect.
fn pane_rects(h: &mut Harness<'static, PlannerApp>) -> Vec<(Tab, egui::Rect, Option<egui::Rect>)> {
    use crate::widgets::{pane_probe, Pane};
    let trip_id = trip_named(h, "Weekend la Lisabona").id;
    let mut found = Vec::new();
    for tab in [Tab::Ideas, Tab::Notes, Tab::Trips] {
        h.state_mut().tab = tab;
        let note_id = note_named(h, "Idei pentru vara asta").id;
        h.state_mut().notes.select((tab == Tab::Notes).then_some(note_id));
        h.state_mut().trips.select((tab == Tab::Trips).then(|| trip_id.clone()));
        h.state_mut().reload_all();
        if tab == Tab::Ideas {
            select(h, "Mobilă la comandă");
        }
        h.run_steps(4);
        let now = h.ctx.cumulative_frame_nr();
        let fresh = |role| {
            pane_probe(&h.ctx, role)
                .filter(|(_, frame)| now.saturating_sub(*frame) <= 1)
                .map(|(rect, _)| rect)
        };
        let detail = fresh(Pane::Detail).unwrap_or_else(|| panic!("{tab:?} paints no detail card"));
        found.push((tab, detail, fresh(Pane::List)));
    }
    found
}

#[test]
fn every_list_and_detail_screen_has_the_detail_card_in_the_same_place() {
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        for size in [egui::vec2(1200.0, 800.0), egui::vec2(700.0, 800.0)] {
            let mut h = harness(theme, size);
            let rects = pane_rects(&mut h);
            let (_, first, _) = rects[0];
            for (tab, detail, list) in &rects {
                let at = format!("{tab:?} at {size:?} {theme:?}");
                assert!((detail.left() - first.left()).abs() < 1.0, "{at}: detail x");
                assert!((detail.width() - first.width()).abs() < 1.0, "{at}: detail width");
                assert!(detail.bottom() > size.y - 40.0, "{at}: detail reaches the bottom");
                if let Some(list) = list {
                    assert!(list.bottom() > size.y - 40.0, "{at}: list reaches the bottom");
                    assert!(list.right() <= detail.left(), "{at}: list sits left of detail");
                }
            }
        }
    }
}

/// Needs a GPU adapter for offscreen rendering; headless Windows CI runners have none.
#[test]
#[cfg_attr(windows, ignore)]
fn render_every_screen_light_and_dark_at_two_sizes() {
    use crate::app::Tab;
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let outs = [
        manifest.join("../../target/ui-snapshots"),
        manifest.join("../../screenshots"),
    ];
    for out in &outs {
        std::fs::create_dir_all(out).unwrap();
    }
    for (theme, suffix) in [(egui::Theme::Light, "light"), (egui::Theme::Dark, "dark")] {
        let mut h = Harness::builder()
            .with_size(egui::vec2(1200.0, 800.0))
            .with_theme(theme)
            .wgpu()
            .build_eframe(build);
        select(&mut h, "Mobilă la comandă");
        // The featured trip on Azi shows its preparation progress.
        let conference = trip_named(&h, "Festival de jazz la Viena");
        let engine = &mut h.state_mut().engine;
        let done = engine.add_trip_prep(&conference.id, "Înscrie-te").unwrap();
        engine.toggle_trip_prep(&done.id).unwrap();
        engine.add_trip_prep(&conference.id, "Trimite rezumatul").unwrap();
        engine.add_trip_prep(&conference.id, "Rezervă cazarea").unwrap();
        let task_id = h
            .state()
            .tasks
            .tasks
            .iter()
            .find(|t| t.title == "Comandă mostre de blat")
            .unwrap()
            .id
            .clone();
        let note_id = note_named(&h, "Idei pentru vara asta").id;
        let trip_id = trip_named(&h, "Weekend la Lisabona").id;
        let shots: [(&str, Tab, Option<Action>); 10] = [
            ("today", Tab::Today, None),
            ("settings", Tab::Settings, None),
            ("ideas", Tab::Ideas, None),
            ("tasks", Tab::Tasks, None),
            ("tasks-themes", Tab::Tasks, None),
            ("tasks-open", Tab::Tasks, Some(Action::GoToTask(task_id))),
            ("notes", Tab::Notes, None),
            ("notes-open", Tab::Notes, Some(Action::GoToNote(note_id))),
            ("trips", Tab::Trips, None),
            (
                "trips-open",
                Tab::Trips,
                Some(Action::OpenLink(planner_core::LinkKind::Trip, trip_id)),
            ),
        ];
        for (size, name) in [
            (egui::vec2(1200.0, 800.0), "1200x800"),
            (egui::vec2(700.0, 800.0), "700x800"),
        ] {
            h.set_size(size);
            for (screen, tab, open) in shots.clone() {
                h.state_mut().apply(Action::GoToTab(tab));
                h.state_mut().tasks.by_theme = screen == "tasks-themes";
                h.state_mut().notes.select(None);
                h.state_mut().tasks.select(None);
                h.state_mut().trips.select(None);
                if let Some(action) = open {
                    h.state_mut().apply(action);
                }
                h.state_mut().reload_all();
                h.run_steps(4);
                let image = h.render().unwrap();
                for out in &outs {
                    image.save(out.join(format!("{screen}-{name}-{suffix}.png"))).unwrap();
                }
            }
        }
    }
    assert!(!DEFAULT_IDEA_ID.is_empty());
}

/// The screens added for the activity report, the notes of a trip, the article assessment and the calendar.
#[test]
#[cfg_attr(windows, ignore)]
fn render_the_report_screens_light_and_dark() {
    use crate::app::Tab;
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let outs = [
        manifest.join("../../target/ui-snapshots"),
        manifest.join("../../screenshots"),
    ];
    for out in &outs {
        std::fs::create_dir_all(out).unwrap();
    }
    for (theme, suffix) in [(egui::Theme::Light, "light"), (egui::Theme::Dark, "dark")] {
        let save = |h: &mut Harness<'static, PlannerApp>, screen: &str| {
            h.run_steps(4);
            let image = h.render().unwrap();
            for out in &outs {
                image.save(out.join(format!("{screen}-1200x800-{suffix}.png"))).unwrap();
            }
        };
        let mut h = Harness::builder()
            .with_size(egui::vec2(1200.0, 800.0))
            .with_theme(theme)
            .wgpu()
            .build_eframe(build);
        // The activity list for the whole sample period.
        h.state_mut().apply(Action::ShowActivities);
        h.state_mut().apply(Action::LoadActivities {
            from: chrono::NaiveDate::from_ymd_opt(2000, 1, 1).unwrap(),
            to: chrono::NaiveDate::from_ymd_opt(2100, 12, 31).unwrap(),
        });
        save(&mut h, "activities");
        h.state_mut().activities.open = false;

        // A next step finished on Azi, and the one after it asked for.
        go(&mut h, Tab::Today);
        mouse_on(&mut h, "Pasul e făcut la „Renovarea bucătăriei”");
        save(&mut h, "today-step");

        // An open task, then its calendar and its menu.
        go(&mut h, Tab::Tasks);
        let task = task_named(&h, "Reînnoiește pașaportul");
        h.state_mut().tasks.select(Some(task.id.clone()));
        h.run_steps(3);
        save(&mut h, "tasks-edit");
        h.get_by_role_and_label(egui::Role::ComboBox, tr("tasks.field_due"))
            .click_accesskit();
        save(&mut h, "calendar");
        h.state_mut().tasks.select(None);
        h.run_steps(3);
        h.state_mut().tasks.select(Some(task.id));
        h.run_steps(3);
        press(&mut h, tr("tasks.more"));
        save(&mut h, "tasks-menu");
        h.key_press(egui::Key::Escape);
        h.run_steps(3);
        h.state_mut().tasks.by_theme = true;
        save(&mut h, "tasks-themes-open");
        h.state_mut().tasks.by_theme = false;
        h.state_mut().tasks.select(None);

        // An article just added, with its skeleton.
        h.state_mut().notes.filter = Some("articol".to_string());
        h.state_mut().apply(Action::NewNote);
        save(&mut h, "notes-new-article");
        mouse_on(&mut h, tr("note.label_add"));
        h.event(egui::Event::Text("e".to_string()));
        save(&mut h, "notes-label");
        h.key_press(egui::Key::Escape);
        h.run_steps(3);
        h.state_mut().apply(Action::EditLabels);
        h.run_steps(3);
        press(&mut h, "Șterge eticheta „decizie”");
        save(&mut h, "labels");
        press(&mut h, "Renunță");

        // The colors a theme can have.
        select(&mut h, "Renovarea bucătăriei");
        go(&mut h, Tab::Ideas);
        press(&mut h, tr("ideas.more"));
        save(&mut h, "ideas-menu");
        h.key_press(egui::Key::Escape);
        h.run_steps(3);

        // A trip with its notes.
        go(&mut h, Tab::Trips);
        let trip = trip_named(&h, "Weekend la Lisabona").id;
        h.state_mut().trips.select(Some(trip));
        h.run_steps(3);
        save(&mut h, "trips-notes");
    }
}

// ---------------------------------------------------------------------------------------------- Note

fn note_named(h: &Harness<'static, PlannerApp>, title: &str) -> planner_core::Note {
    h.state()
        .notes
        .notes
        .iter()
        .find(|n| n.title == title)
        .unwrap_or_else(|| panic!("no note {title}"))
        .clone()
}

fn engine_note(h: &Harness<'static, PlannerApp>, id: &str) -> planner_core::Note {
    h.state().engine.get_note(id).unwrap()
}

fn open_note(h: &mut Harness<'static, PlannerApp>, title: &str) {
    let id = note_named(h, title).id;
    h.state_mut().apply(Action::GoToNote(id));
    h.run_steps(3);
}

#[test]
fn opening_a_note_shows_its_text_and_links() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    open_note(&mut h, "Idei pentru vara asta");
    assert!(h.state().notes.body_text().contains("mai mult soare"));
    let note = note_named(&h, "Idei pentru vara asta");
    let kinds: Vec<_> = note.links.iter().map(|l| l.target_kind).collect();
    assert!(kinds.contains(&planner_core::LinkKind::Idea));
    assert!(kinds.contains(&planner_core::LinkKind::Note));
    assert!(kinds.contains(&planner_core::LinkKind::Task));
    // The chips open what they name; the idea stands in the head, in the color of its theme.
    mouse_on(&mut h, "Confirmă data montajului");
    assert_eq!(h.state().tab, Tab::Tasks);
    open_note(&mut h, "Idei pentru vara asta");
    press(&mut h, "Grădina de pe balcon ›");
    assert_eq!(h.state().tab, Tab::Ideas);
    assert_eq!(selected_title(&h), "Grădina de pe balcon");
}

#[test]
fn typed_text_is_saved_when_the_field_is_left_and_links_follow() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    open_note(&mut h, "Lista pentru magazin");
    press(&mut h, "Editează");
    let id = note_named(&h, "Lista pentru magazin").id;
    let field = h.get_by_role_and_label(egui::Role::MultilineTextInput, tr("notes.field_body"));
    field.focus();
    h.run_steps(2);
    h.get_by_role_and_label(egui::Role::MultilineTextInput, tr("notes.field_body"))
        .type_text(" Vezi [[Grădina de pe balcon]].");
    h.run_steps(2);
    assert!(h.state().notes.body_text().ends_with("[[Grădina de pe balcon]]."));
    h.key_press(egui::Key::Tab);
    h.run_steps(3);
    let saved = engine_note(&h, &id);
    assert!(saved.body.ends_with("[[Grădina de pe balcon]]."), "{}", saved.body);
    assert!(saved
        .links
        .iter()
        .any(|l| l.target_kind == planner_core::LinkKind::Idea
            && l.target_title.as_deref() == Some("Grădina de pe balcon")));
}

#[test]
fn leaving_a_note_for_another_saves_what_was_typed() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    open_note(&mut h, "Lista pentru magazin");
    press(&mut h, "Editează");
    let id = note_named(&h, "Lista pentru magazin").id;
    h.get_by_role_and_label(egui::Role::MultilineTextInput, tr("notes.field_body"))
        .focus();
    h.run_steps(2);
    h.get_by_role_and_label(egui::Role::MultilineTextInput, tr("notes.field_body"))
        .type_text(" Adăugat.");
    h.run_steps(2);
    mouse_on(&mut h, "Discuția cu meșterul");
    assert!(engine_note(&h, &id).body.ends_with("Adăugat."));
}

#[test]
fn the_title_can_be_changed_but_not_emptied() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    open_note(&mut h, "Lista pentru magazin");
    press(&mut h, "Editează");
    let id = note_named(&h, "Lista pentru magazin").id;
    replace_text(&mut h, "Titlu", "Lista finală");
    assert_eq!(engine_note(&h, &id).title, "Lista finală");
    replace_text(&mut h, "Titlu", "");
    assert_eq!(engine_note(&h, &id).title, "Lista finală");
    assert_eq!(h.state().notes.selected.as_deref(), Some(id.as_str()));
}

#[test]
fn the_preview_turns_links_into_chips_that_jump() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    open_note(&mut h, "Idei pentru vara asta");
    assert!(h.state().notes.preview, "reading is the default mode");
    h.get_by_role_and_label(egui::Role::Button, "Grădina de pe balcon")
        .click_accesskit();
    h.run_steps(3);
    assert_eq!(h.state().tab, Tab::Ideas);
    assert_eq!(selected_title(&h), "Grădina de pe balcon");
}

#[test]
fn a_link_to_nothing_is_marked_and_does_not_jump() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    open_note(&mut h, "Lista pentru magazin");
    let id = note_named(&h, "Lista pentru magazin").id;
    h.state_mut().apply(Action::UpdateNote {
        id,
        patch: planner_core::NotePatch {
            body: Some("Vezi [[Nu există]].".into()),
            ..Default::default()
        },
    });
    h.run_steps(3);
    h.get_by_label("Nu există");
    assert_eq!(h.state().tab, Tab::Notes);
}

#[test]
fn links_can_be_added_and_removed_by_hand() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    open_note(&mut h, "Lista pentru magazin");
    let id = note_named(&h, "Lista pentru magazin").id;
    press(&mut h, "Editează");
    let oct = idea_id(&h, "Legume");
    h.state_mut().apply(Action::LinkNote {
        note: id.clone(),
        kind: planner_core::LinkKind::Idea,
        target: oct.clone(),
    });
    h.run_steps(3);
    assert_eq!(engine_note(&h, &id).links.len(), 1);
    press(&mut h, "Scoate legătura");
    assert!(engine_note(&h, &id).links.is_empty());
}

#[test]
fn archiving_a_note_asks_first() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    open_note(&mut h, "Lista pentru magazin");
    let before = h.state().notes.notes.len();
    press(&mut h, tr("notes.more"));
    press(&mut h, "Arhivează");
    assert_eq!(h.state().notes.notes.len(), before, "nothing happens before the answer");
    press(&mut h, "Arhivează");
    assert_eq!(h.state().notes.notes.len(), before - 1);
    assert!(h.state().notes.selected.is_none());
}

#[test]
fn notes_linked_to_an_idea_a_task_or_an_article_open_from_their_panels() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    select(&mut h, "Grădina de pe balcon");
    h.get_by_role_and_label(egui::Role::Button, "Idei pentru vara asta")
        .click_accesskit();
    h.run_steps(3);
    assert_eq!(h.state().tab, Tab::Notes);
    assert!(h.state().notes.selected.is_some());

    let task = task_named(&h, "Confirmă data montajului").id;
    go(&mut h, Tab::Tasks);
    h.state_mut().tasks.select(Some(task));
    h.run_steps(3);
    h.get_by_role_and_label(egui::Role::Button, "Idei pentru vara asta")
        .click_accesskit();
    h.run_steps(3);
    assert_eq!(h.state().tab, Tab::Notes);
}

// ------------------------------------------------------------------------------------------ Deplasări

fn trip_named(h: &Harness<'static, PlannerApp>, title: &str) -> planner_core::Trip {
    h.state()
        .trips
        .trips
        .iter()
        .find(|t| t.title == title)
        .unwrap_or_else(|| panic!("no trip {title}"))
        .clone()
}

fn open_trip(h: &mut Harness<'static, PlannerApp>, title: &str) -> String {
    go(h, Tab::Trips);
    h.get_by_role_and_label(egui::Role::Button, title).click_accesskit();
    h.run_steps(3);
    trip_named(h, title).id
}

#[test]
fn trips_are_listed_and_open_with_their_costs_and_totals() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    go(&mut h, Tab::Trips);
    assert_eq!(h.state().trips.trips.len(), 3);
    let id = open_trip(&mut h, "Weekend la Lisabona");
    // One big total per currency, never converted into each other.
    assert_eq!(h.state().trips.totals_of(&id).len(), 2);
    assert!(h.query_all_by_label("360.50 EUR").count() > 0);
    assert!(h.query_all_by_label("80.00 RON").count() > 0);
    h.get_by_label("1 din 3");
}

#[test]
fn a_cost_is_added_in_minor_units_and_a_bad_amount_is_refused() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    let id = open_trip(&mut h, "Festival de jazz la Viena");
    h.get_by_label("Niciun cost încă.");
    press(&mut h, "Editează");
    type_into(&mut h, "Pentru ce", "Bilet de avion");
    type_into(&mut h, "Sumă", "12x");
    h.get_by_label("Scrie suma ca 123.45.");
    assert!(format!("{:?}", h.get_by_role_and_label(egui::Role::Button, "Adaugă cost")).contains("disabled: true"));
    replace_text(&mut h, "Sumă", "123,45");
    press(&mut h, "Adaugă cost");
    let trip = trip_named(&h, "Festival de jazz la Viena");
    assert_eq!(trip.id, id);
    assert_eq!(trip.costs.len(), 1);
    assert_eq!(trip.costs[0].amount_minor, 12345);
    assert_eq!(trip.costs[0].currency, "EUR");
    assert_eq!(h.state().trips.totals_of(&id)[0].amount_minor, 12345);
    press(&mut h, "Șterge costul");
    assert!(trip_named(&h, "Festival de jazz la Viena").costs.is_empty());
}

#[test]
fn dates_are_validated_and_saved_when_the_field_is_left() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    open_trip(&mut h, "Festival de jazz la Viena");
    press(&mut h, "Editează");
    let before = trip_named(&h, "Festival de jazz la Viena").deadline_date;
    replace_text(&mut h, "Termen", "31/12");
    h.get_by_label("Scrie data ca AAAA-LL-ZZ, de pildă 2026-12-31.");
    assert_eq!(trip_named(&h, "Festival de jazz la Viena").deadline_date, before);
    replace_text(&mut h, "Termen", "2026-12-31");
    assert_eq!(
        trip_named(&h, "Festival de jazz la Viena").deadline_date,
        NaiveDate::from_ymd_opt(2026, 12, 31)
    );
    replace_text(&mut h, "Termen", "");
    assert_eq!(trip_named(&h, "Festival de jazz la Viena").deadline_date, None);
}

#[test]
fn the_preparation_list_adds_ticks_and_removes() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    open_trip(&mut h, "Festival de jazz la Viena");
    h.get_by_label("Nimic de pregătit încă.");
    press(&mut h, "Editează");
    type_into(&mut h, "Ce trebuie pregătit", "Printează biletele");
    press(&mut h, "Adaugă pasul");
    let trip = trip_named(&h, "Festival de jazz la Viena");
    assert_eq!(trip.preps.len(), 1);
    assert!(!trip.preps[0].done);
    h.get_by_role_and_label(egui::Role::CheckBox, "Printează biletele")
        .click_accesskit();
    h.run_steps(3);
    assert!(trip_named(&h, "Festival de jazz la Viena").preps[0].done);
    press(&mut h, "Șterge din listă");
    assert!(trip_named(&h, "Festival de jazz la Viena").preps.is_empty());
}

#[test]
fn a_new_trip_needs_a_title_and_is_selected() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    go(&mut h, Tab::Trips);
    press(&mut h, "Deplasare nouă");
    type_into(&mut h, "Titlul ideii", "Școala de vară");
    press(&mut h, "Salvează");
    let t = trip_named(&h, "Școala de vară");
    assert_eq!(h.state().trips.selected.as_deref(), Some(t.id.as_str()));
}

// ------------------------------------------------------------------- "de verificat" for notes and trips

#[test]
fn a_trip_on_today_opens_the_trips_screen() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    go(&mut h, Tab::Today);
    h.get_by_role_and_label(egui::Role::Button, "5 zile Festival de jazz la Viena")
        .click_accesskit();
    h.run_steps(3);
    assert_eq!(h.state().tab, Tab::Trips);
    assert_eq!(
        h.state().trips.selected.as_deref(),
        Some(trip_named(&h, "Festival de jazz la Viena").id.as_str())
    );
}

// ------------------------------------------------------------------------------------------ typed text and links

/// A real click: press and release in separate frames, so the focus leaves a field as it does for a person.
fn mouse_click(h: &mut Harness<'static, PlannerApp>, pos: egui::Pos2) {
    h.event(egui::Event::PointerMoved(pos));
    h.step();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        });
        h.run_steps(2);
    }
    h.run_steps(3);
}

fn mouse_on(h: &mut Harness<'static, PlannerApp>, label: &str) {
    let pos = h
        .get_all_by_label(label)
        .next()
        .unwrap_or_else(|| panic!("no widget {label:?}"))
        .rect()
        .center();
    mouse_click(h, pos);
}

fn type_more(h: &mut Harness<'static, PlannerApp>, label: &str) {
    h.get_by_role_and_label(egui::Role::TextInput, label).focus();
    h.run_steps(2);
    h.get_by_role_and_label(egui::Role::TextInput, label).type_text("XYZ");
    h.run_steps(2);
}

#[test]
fn an_idea_description_is_saved_when_the_screen_changes_and_when_the_app_quits() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    select(&mut h, "Grădina de pe balcon");
    let id = idea_id(&h, "Grădina de pe balcon");
    let saved = |h: &Harness<'static, PlannerApp>| h.state().engine.get_idea(&id).unwrap();
    type_more(&mut h, tr("ideas.description_hint"));
    mouse_on(&mut h, "Note");
    assert_eq!(h.state().tab, Tab::Notes);
    assert!(saved(&h).description.contains("XYZ"));

    go(&mut h, Tab::Ideas);
    type_more(&mut h, tr("ideas.next_step"));
    eframe::App::on_exit(h.state_mut());
    assert!(saved(&h).next_step.contains("XYZ"));
}

#[test]
fn a_dialog_blocks_what_is_under_it_and_survives_a_refusal() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    go(&mut h, Tab::Tasks);
    h.state_mut().apply(Action::NewTask);
    h.run_steps(3);
    type_into(&mut h, "Task nou (Enter îl adaugă)", "Titlu lung");
    mouse_on(&mut h, "Note");
    assert_eq!(h.state().tab, Tab::Tasks, "the sidebar is under the dialog");
    mouse_on(&mut h, "Pe teme");
    assert!(!h.state().tasks.by_theme);
    let typed = h
        .get_by_role_and_label(egui::Role::TextInput, "Task nou (Enter îl adaugă)")
        .value();
    assert_eq!(typed.as_deref(), Some("Titlu lung"));
    // The lists of the dialog itself still open and work.
    mouse_on(&mut h, tr("tasks.idea_label"));
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    h.get_by_role_and_label(egui::Role::TextInput, "Task nou (Enter îl adaugă)");
    mouse_on(&mut h, "Salvează");
    task_named(&h, "Titlu lung");
    // Once it is closed the screen answers again.
    mouse_on(&mut h, "Note");
    assert_eq!(h.state().tab, Tab::Notes);

    // Refused by the Engine: the dialog stays, with the text.
    select(&mut h, "Grădina de pe balcon");
    go(&mut h, Tab::Ideas);
    let id = idea_id(&h, "Grădina de pe balcon");
    h.state_mut()
        .apply(Action::NewAttachment(planner_core::AttachmentTarget::Idea, id));
    h.run_steps(3);
    click(&mut h, "Fișier");
    type_into(&mut h, tr("attachments.file_hint"), "poza.png");
    click(&mut h, "Salvează");
    h.get_by_label("Atașează un fișier sau un link");
    h.get_by_label(tr("error.local_path"));
}

#[test]
fn a_parent_is_added_and_removed_from_the_idea_menu() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    select(&mut h, "Buget");
    let id = idea_id(&h, "Buget");
    press(&mut h, tr("ideas.more"));
    press(&mut h, "Scoate părintele „Grădina de pe balcon”");
    assert!(!h.state().ideas.links.iter().any(|(i, _)| *i == id));
    press(&mut h, tr("ideas.more"));
    press(&mut h, "Adaugă un părinte");
    h.get_by_role_and_label(egui::Role::ComboBox, "Adaugă un părinte")
        .click_accesskit();
    h.run_steps(3);
    h.get_all_by_role_and_label(egui::Role::Button, "Grădina de pe balcon")
        .last()
        .unwrap()
        .click_accesskit();
    h.run_steps(3);
    press(&mut h, "Salvează");
    assert!(h.state().ideas.links.iter().any(|(i, _)| *i == id));
}

// ------------------------------------------------------------------------------------------ Idei and Note as one

fn add_field(h: &mut Harness<'static, PlannerApp>, text: &str) {
    h.get_by_role_and_label(egui::Role::TextInput, tr("add.what")).focus();
    h.run_steps(2);
    h.get_by_role_and_label(egui::Role::TextInput, tr("add.what"))
        .type_text(text);
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
}

#[test]
fn text_typed_anywhere_is_saved_whatever_is_clicked_next() {
    for target in ["Calendar de plantare", "Azi", "Gata"] {
        let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 1400.0));
        open_note(&mut h, "Discuția cu meșterul");
        let id = h.state().notes.selected.clone().unwrap();
        press(&mut h, "Editează");
        type_more(&mut h, tr("notes.field_title"));
        mouse_on(&mut h, target);
        assert!(engine_note(&h, &id).title.contains("XYZ"), "note, then {target}");
    }
    for target in ["Sună la al doilea atelier", "Azi", tr("tasks.close")] {
        let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 1400.0));
        go(&mut h, Tab::Tasks);
        let id = task_named(&h, "Reînnoiește pașaportul").id;
        h.state_mut().tasks.select(Some(id.clone()));
        h.run_steps(3);
        type_more(&mut h, tr("tasks.field_title"));
        mouse_on(&mut h, target);
        let saved = h.state().engine.get_task(&id).unwrap().title;
        assert!(saved.contains("XYZ"), "task, then {target}");
    }
    for target in ["Festival de jazz la Viena", "Azi", "Gata"] {
        let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
        let id = open_trip(&mut h, "Weekend la Lisabona");
        press(&mut h, "Editează");
        type_more(&mut h, tr("trips.field_deadline_label"));
        mouse_on(&mut h, target);
        let trips = h.state().engine.list_trips().unwrap();
        let saved = &trips.iter().find(|t| t.id == id).unwrap().deadline_label;
        assert!(saved.contains("XYZ"), "trip, then {target}");
    }
}

#[test]
fn ideas_are_added_in_the_tree_at_every_level() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    let add = |h: &mut Harness<'static, PlannerApp>, plus: &str, title: &str| {
        mouse_on(h, plus);
        // The cursor is already in the field.
        h.event(egui::Event::Text(title.to_string()));
        h.run_steps(2);
        h.key_press(egui::Key::Enter);
        h.run_steps(4);
        assert_eq!(selected_title(h), title, "it opens");
    };
    add(&mut h, "Temă nouă", "O temă");
    add(&mut h, "Subtemă nouă în „O temă”", "O subtemă");
    add(&mut h, "Subiect nou în „O subtemă”", "Un subiect");
    let get = |h: &Harness<'static, PlannerApp>, title: &str| h.state().engine.get_idea(&idea_id(h, title)).unwrap();
    assert_eq!(get(&h, "Un subiect").parent_id, Some(get(&h, "O subtemă").id));
    assert_eq!(get(&h, "O subtemă").parent_id, Some(get(&h, "O temă").id));
    // Nothing goes below a topic, and Escape puts the field away.
    assert!(h.query_by_label("Subiect nou în „Un subiect”").is_none());
    mouse_on(&mut h, "Temă nouă");
    let field = |h: &Harness<'static, PlannerApp>| {
        h.query_by_role_and_label(egui::Role::TextInput, "Titlul ideii")
            .is_some()
    };
    assert!(field(&h));
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(!field(&h));
}

#[test]
fn a_task_or_a_note_is_added_inside_the_idea() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 1400.0));
    select(&mut h, "Roșii cherry");
    let id = idea_id(&h, "Roșii cherry");
    add_field(&mut h, "Un task din idee");
    assert_eq!(task_named(&h, "Un task din idee").idea_ids, std::slice::from_ref(&id));
    // The cursor stays: the next one can be typed at once.
    h.event(egui::Event::Text("Încă unul".to_string()));
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    task_named(&h, "Încă unul");

    press(&mut h, tr("add.note"));
    add_field(&mut h, "O notiță din idee");
    let note = note_named(&h, "O notiță din idee");
    assert_eq!((note.labels.len(), note.date), (0, today()));
    assert_eq!(crate::notes_view::ideas_of(&note), [id]);
    // Its notes can be narrowed to a label.
    press(&mut h, "experiment");
    assert!(h.query_by_label("O notiță din idee").is_none());
    h.get_by_label("Pământ de flori contra compost");
    press(&mut h, tr("notes.filter_all"));
    // It opens from the idea, ready to be filled in, and leads back.
    mouse_on(&mut h, "O notiță din idee");
    assert_eq!(h.state().tab, Tab::Notes);
    assert!(!h.state().notes.preview);
    press(&mut h, "Roșii cherry ›");
    assert_eq!(selected_title(&h), "Roșii cherry");
}

#[test]
fn the_color_of_a_theme_is_chosen_from_its_menu_and_carried_below() {
    use planner_core::IdeaColor;
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    select(&mut h, "Renovarea bucătăriei");
    press(&mut h, tr("ideas.more"));
    press(&mut h, "turcoaz");
    for title in ["Renovarea bucătăriei", "Mobilă la comandă", "Dulapuri suspendate"] {
        let id = idea_id(&h, title);
        assert_eq!(h.state().catalog.color(&id), IdeaColor::Teal, "{title}");
    }
    // Only themes choose.
    select(&mut h, "Mobilă la comandă");
    press(&mut h, tr("ideas.more"));
    assert!(h.query_by_label("turcoaz").is_none());
}

#[test]
fn notes_are_filtered_by_label_searched_and_drawn_only_where_visible() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    go(&mut h, Tab::Notes);
    let all = titles(&h).len();
    for what in ["articol", "experiment", "decizie"] {
        press(&mut h, what);
        assert!((1..all).contains(&titles(&h).len()), "{what}");
    }
    press(&mut h, "Toate");
    h.state_mut().notes.query = "BALCOANE ghid".to_string();
    h.run_steps(3);
    assert_eq!(titles(&h), ["Ghid pentru balcoane însorite"]);
    h.state_mut().notes.query = "zzzz".to_string();
    h.run_steps(3);
    h.get_by_label(tr("notes.empty_filtered"));
    h.state_mut().notes.query.clear();
    for n in 0..1500 {
        h.state_mut()
            .engine
            .add_note(&format!("Notă de probă {n:04}"), "")
            .unwrap();
    }
    go(&mut h, Tab::Notes);
    assert_eq!(titles(&h).len(), all + 1500);
    let drawn = h.query_all_by_role(egui::Role::Button).count();
    assert!(drawn < 80, "{drawn} buttons were built");
}

#[test]
fn a_new_note_waits_for_its_title_and_takes_any_labels() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    go(&mut h, Tab::Notes);
    press(&mut h, "experiment");
    mouse_on(&mut h, "Notiță nouă");
    // The title is selected: typing replaces it.
    h.event(egui::Event::Text("Titlul meu".to_string()));
    h.run_steps(2);
    h.key_press(egui::Key::Tab);
    h.run_steps(4);
    let id = note_named(&h, "Titlul meu").id;
    let labels = |h: &Harness<'static, PlannerApp>| engine_note(h, &id).labels;
    assert_eq!(labels(&h), ["experiment"], "it carries the label being looked at");
    assert!(engine_note(&h, &id).body.is_empty());

    // The button opens a field for any word, with the list of labels under it.
    let open = |h: &mut Harness<'static, PlannerApp>| {
        mouse_on(h, tr("note.label_add"));
        h.run_steps(3);
        assert!(h
            .get_by_role_and_label(egui::Role::TextInput, tr("note.label_new"))
            .is_focused());
    };
    let write = |h: &mut Harness<'static, PlannerApp>, word: &str| {
        h.event(egui::Event::Text(word.to_string()));
        h.run_steps(3);
    };
    open(&mut h);
    write(&mut h, "rețetă de iarnă");
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    open(&mut h);
    write(&mut h, "Articol");
    // Already in the list in another case: it is that one, not a second.
    assert!(h.query_by_label("Adaugă „Articol”").is_none());
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    assert_eq!(labels(&h), ["experiment", "rețetă de iarnă", "articol"]);
    open(&mut h);
    let used = h
        .get_all_by_role_and_label(egui::Role::Button, "decizie")
        .last()
        .unwrap()
        .rect();
    mouse_click(&mut h, used.center());
    h.run_steps(3);
    press(&mut h, "Scoate eticheta „articol”");
    assert_eq!(labels(&h), ["experiment", "rețetă de iarnă", "decizie"]);

    // A label just made is in the list of every other note, and a second click takes it off.
    open_note(&mut h, "Discuția cu meșterul");
    let other = h.state().notes.selected.clone().unwrap();
    for expected in [&["rețetă de iarnă"][..], &[]] {
        open(&mut h);
        let row = h
            .get_all_by_role_and_label(egui::Role::Button, "rețetă de iarnă")
            .last()
            .unwrap()
            .rect();
        mouse_click(&mut h, row.center());
        h.run_steps(3);
        assert_eq!(engine_note(&h, &other).labels, expected);
    }
    open_note(&mut h, "Titlul meu");

    // Escape gives up on it; a click elsewhere keeps what was typed.
    open(&mut h);
    write(&mut h, "greșit");
    h.key_press(egui::Key::Escape);
    h.run_steps(4);
    assert_eq!(labels(&h).len(), 3);
    open(&mut h);
    write(&mut h, "uitată");
    mouse_on(&mut h, "Pământ de flori contra compost");
    assert_eq!(labels(&h).last().unwrap(), "uitată");
}

#[test]
fn the_list_of_labels_is_edited_in_one_place() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    go(&mut h, Tab::Notes);
    press(&mut h, "articol");
    let shown = titles(&h).len();
    let open = |h: &mut Harness<'static, PlannerApp>| {
        press(h, tr("common.more"));
        press(h, tr("labels.edit"));
    };
    let names = |h: &Harness<'static, PlannerApp>| -> Vec<String> {
        h.state().notes.labels.iter().map(|l| l.name.clone()).collect()
    };
    open(&mut h);
    replace_text(&mut h, "Redenumește „articol”", "de citit");
    press(&mut h, "Șterge eticheta „decizie”");
    h.get_by_label_contains("se scoate de pe");
    type_into(&mut h, tr("labels.new"), "acasă");
    assert_eq!(names(&h).len(), 3, "nothing changes before saving");
    press(&mut h, "Salvează");
    assert_eq!(names(&h), ["de citit", "experiment", "acasă"]);
    assert_eq!(
        h.state().notes.filter.as_deref(),
        Some("de citit"),
        "still narrowed to it"
    );
    assert_eq!(titles(&h).len(), shown);

    // Giving up changes nothing; a name already taken is refused and the list stays open.
    open(&mut h);
    press(&mut h, "Șterge eticheta „experiment”");
    press(&mut h, tr("labels.keep"));
    replace_text(&mut h, "Redenumește „acasă”", "Experiment");
    press(&mut h, "Salvează");
    h.get_by_role_and_label(egui::Role::TextInput, "Redenumește „acasă”");
    press(&mut h, "Renunță");
    assert_eq!(names(&h), ["de citit", "experiment", "acasă"]);
}

#[test]
fn a_search_hit_opens_the_note_even_when_a_filter_hides_it() {
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    h.state_mut().notes.filter = Some("articol".to_string());
    go(&mut h, Tab::Today);
    h.state_mut().global_query = "cuarț comandă".to_string();
    h.run_steps(4);
    let hit = h.state().global_hits_for_tests()[0].clone();
    mouse_on(&mut h, &format!("{} · {}", tr("today.kind_note"), hit.title));
    assert_eq!(h.state().tab, Tab::Notes);
    assert_eq!(h.state().notes.selected, Some(hit.id));
    assert!(titles(&h).contains(&hit.title));
}

#[test]
fn cmd_n_adds_what_the_screen_is_about() {
    let press_n = |h: &mut Harness<'static, PlannerApp>, tab: Tab| {
        go(h, tab);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::N);
        h.run_steps(4);
    };
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    press_n(&mut h, Tab::Ideas);
    h.event(egui::Event::Text("Direct din taste".to_string()));
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    task_named(&h, "Direct din taste");
    let notes = h.state().notes.notes.len();
    press_n(&mut h, Tab::Notes);
    assert_eq!(h.state().notes.notes.len(), notes + 1);
    press_n(&mut h, Tab::Tasks);
    let field = h.get_by_role_and_label(egui::Role::TextInput, tr("add.hint_task"));
    assert!(field.is_focused());
}

#[test]
fn detail_cards_keep_their_width_while_editing() {
    use crate::widgets::{pane_probe, Pane};
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 800.0));
    let width = |h: &Harness<'static, PlannerApp>| pane_probe(&h.ctx, Pane::Detail).unwrap().0.width();
    go(&mut h, Tab::Ideas);
    let normal = width(&h);
    open_note(&mut h, "Discuția cu meșterul");
    press(&mut h, "Editează");
    assert!((width(&h) - normal).abs() < 1.0, "note: {} / {normal}", width(&h));
    open_trip(&mut h, "Weekend la Lisabona");
    press(&mut h, "Editează");
    assert!((width(&h) - normal).abs() < 1.0, "trip: {} / {normal}", width(&h));
}

#[test]
fn settings_is_a_page_and_a_new_version_is_announced() {
    use crate::update::{Problem, State, Updater};
    let mut h = harness(egui::Theme::Light, egui::vec2(1200.0, 900.0));
    press(&mut h, tr("settings.title"));
    assert_eq!(h.state().tab, Tab::Settings);
    h.get_by_label(&format!("Versiunea {}", env!("CARGO_PKG_VERSION")));
    press(&mut h, "Întunecat");
    assert_eq!(h.state().theme_mode, ThemeMode::Dark);
    assert!(!h.state().check_updates, "the tests never go online");
    // Looked for today already: turning it on asks again only tomorrow.
    h.state_mut().checked_on = Some(today());
    h.get_by_role_and_label(egui::Role::CheckBox, tr("update.daily"))
        .click_accesskit();
    h.run_steps(2);
    assert!(h.state().check_updates);
    assert_eq!(h.state().updater.state(), &State::Idle);

    // From any screen, with one button; how far it is replaces it.
    let release = crate::update::release_for_test("9.0.0");
    let place = Some(std::path::PathBuf::from("/Applications/X.app"));
    h.state_mut()
        .updater
        .set_for_test(State::Available(release.clone()), place);
    go(&mut h, Tab::Notes);
    h.get_by_label("E gata versiunea 9.0.0");
    h.get_by_role_and_label(egui::Role::Button, tr("update.install"));
    h.state_mut().updater.set_for_test(State::Downloading(40), None);
    h.run_steps(3);
    h.get_by_label("Descarc… 40%");
    // A copy that cannot replace itself leads to the page, and a failure says what happened.
    h.state_mut().updater = Updater::default();
    h.state_mut().updater.set_for_test(State::Available(release), None);
    press(&mut h, tr("settings.title"));
    h.get_by_role_and_label(egui::Role::Button, tr("update.page"));
    h.state_mut()
        .updater
        .set_for_test(State::Failed(Problem::Damaged), None);
    h.run_steps(3);
    h.get_by_label(tr("update.damaged"));
}

/// Draws the pictures in the README again, in English, dark and light in turn:
/// `cargo test -p planner-app readme_pictures -- --ignored`. Kept out of the normal run because the language is
/// one for the whole process.
#[test]
#[ignore = "writes docs/images"]
fn readme_pictures() {
    crate::i18n::set_lang(crate::i18n::Lang::En);
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/images");
    std::fs::create_dir_all(&dir).unwrap();
    let dark = std::cell::Cell::new(false);
    let start = || {
        dark.set(!dark.get());
        let theme = if dark.get() {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        };
        let mut h = Harness::builder()
            .with_size(egui::vec2(1200.0, 760.0))
            .with_pixels_per_point(2.0)
            .with_theme(theme)
            .wgpu()
            .build_eframe(build);
        h.run_steps(3);
        h
    };
    let shot = |mut h: Harness<'static, PlannerApp>, name: &str| {
        h.event(egui::Event::PointerGone);
        h.state_mut().toasts.clear();
        h.run_steps(20);
        h.render().unwrap().save(dir.join(format!("{name}.png"))).unwrap();
    };

    let mut h = start();
    go(&mut h, Tab::Today);
    shot(h, "today");

    let mut h = start();
    select(&mut h, "Custom furniture");
    shot(h, "ideas");

    let mut h = start();
    open_note(&mut h, "Ideas for this summer");
    mouse_on(&mut h, tr("note.label_add"));
    h.event(egui::Event::Text("garden".to_string()));
    shot(h, "notes");

    let mut h = start();
    go(&mut h, Tab::Tasks);
    mouse_on(&mut h, "Order worktop samples");
    shot(h, "tasks-by-day");

    let mut h = start();
    go(&mut h, Tab::Tasks);
    h.state_mut().tasks.by_theme = true;
    shot(h, "tasks-by-theme");

    let mut h = start();
    open_trip(&mut h, "Weekend in Lisbon");
    shot(h, "trips");
}
