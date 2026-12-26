use std::sync::{Arc, Mutex};

use chrono::NaiveDate;

use crate::*;

/// A clock the test moves by hand.
#[derive(Clone)]
struct TestClock(Arc<Mutex<String>>);

impl TestClock {
    fn new(now: &str) -> Self {
        Self(Arc::new(Mutex::new(now.to_string())))
    }

    fn set(&self, now: &str) {
        *self.0.lock().unwrap() = now.to_string();
    }

    fn clock(&self) -> Clock {
        let inner = self.0.clone();
        Arc::new(move || inner.lock().unwrap().clone())
    }
}

const T0: &str = "2026-03-01T09:00:00Z";
const T1: &str = "2026-03-02T09:00:00Z";
const T2: &str = "2026-03-03T09:00:00Z";

fn engine() -> (Engine, TestClock) {
    let clock = TestClock::new(T0);
    (Engine::open_with_clock(None, clock.clock()).unwrap(), clock)
}

fn day(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

fn count(engine: &Engine, sql: &str) -> i64 {
    engine.conn.query_row(sql, [], |row| row.get(0)).unwrap()
}

#[test]
fn migration_creates_schema_at_the_latest_version_and_reopening_is_idempotent() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("planner.db");

    let engine = Engine::open(&path).unwrap();
    assert_eq!(count(&engine, "PRAGMA user_version"), SCHEMA_VERSION);
    assert_eq!(SCHEMA_VERSION, 16);
    assert_eq!(count(&engine, "PRAGMA foreign_keys"), 1);
    let mode: String = engine
        .conn
        .query_row("PRAGMA journal_mode", [], |row| row.get(0))
        .unwrap();
    assert_eq!(mode, "wal");
    for table in [
        "idea",
        "journal_entry",
        "task",
        "task_idea",
        "article",
        "article_idea",
        "note",
        "note_link",
        "trip",
        "trip_cost",
        "trip_prep",
        "search_index",
    ] {
        let found = count(
            &engine,
            &format!("SELECT count(*) FROM sqlite_master WHERE name = '{table}'"),
        );
        assert_eq!(found, 1, "table {table} is missing");
    }
    drop(engine);

    let again = Engine::open(&path).unwrap();
    assert_eq!(count(&again, "PRAGMA user_version"), SCHEMA_VERSION);
    assert_eq!(count(&again, "SELECT count(*) FROM idea"), 1);
}

#[test]
fn full_text_search_table_works() {
    let (engine, _) = engine();
    engine
        .conn
        .execute(
            "INSERT INTO search_index (kind, ref_id, title, body) VALUES ('idea', 'x', 'Învățare', 'rețele')",
            [],
        )
        .unwrap();
    // Diacritics are ignored when matching.
    assert_eq!(
        count(
            &engine,
            "SELECT count(*) FROM search_index WHERE search_index MATCH 'retele'"
        ),
        1
    );
}

#[test]
fn a_database_from_the_future_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("planner.db");
    drop(Engine::open(&path).unwrap());
    rusqlite::Connection::open(&path)
        .unwrap()
        .pragma_update(None, "user_version", 99)
        .unwrap();
    assert!(matches!(
        Engine::open(&path),
        Err(Error::SchemaTooNew { found: 99, .. })
    ));
}

#[test]
fn default_idea_is_seeded_once() {
    let (engine, _) = engine();
    let ideas = engine.list_ideas(false).unwrap();
    assert_eq!(ideas.len(), 1);
    assert_eq!(ideas[0].id, DEFAULT_IDEA_ID);
    assert_eq!(ideas[0].title, DEFAULT_IDEA_TITLE);
    assert_eq!(ideas[0].level, IdeaLevel::Theme);
    assert_eq!(ideas[0].last_move_at, T0);
}

#[test]
fn depth_is_limited_to_theme_subtheme_topic() {
    let (mut engine, _) = engine();
    let theme = engine.add_idea(None, "Rețele", "").unwrap();
    let sub = engine.add_idea(Some(&theme.id), "Graf", "").unwrap();
    let topic = engine.add_idea(Some(&sub.id), "Centralitate", "").unwrap();
    assert_eq!(
        (theme.level, sub.level, topic.level),
        (IdeaLevel::Theme, IdeaLevel::Subtheme, IdeaLevel::Topic)
    );
    assert_eq!(engine.get_idea(&topic.id).unwrap().level, IdeaLevel::Topic);

    let before = count(&engine, "SELECT count(*) FROM idea");
    assert!(matches!(
        engine.add_idea(Some(&topic.id), "Prea adânc", ""),
        Err(Error::MaxDepth)
    ));
    assert_eq!(count(&engine, "SELECT count(*) FROM idea"), before);
    assert!(matches!(
        engine.add_idea(Some("nope"), "x", ""),
        Err(Error::NotFound { .. })
    ));
    assert!(matches!(engine.add_idea(None, "   ", ""), Err(Error::EmptyTitle)));
}

#[test]
fn list_ideas_is_in_tree_order() {
    let (mut engine, _) = engine();
    let a = engine.add_idea(None, "A", "").unwrap();
    engine.add_idea(None, "B", "").unwrap();
    let a1 = engine.add_idea(Some(&a.id), "A1", "").unwrap();
    engine.add_idea(Some(&a.id), "A2", "").unwrap();
    engine.add_idea(Some(&a1.id), "A1x", "").unwrap();

    let order: Vec<_> = engine.list_ideas(false).unwrap().into_iter().map(|i| i.title).collect();
    assert_eq!(order, vec![DEFAULT_IDEA_TITLE, "A", "A1", "A1x", "A2", "B"]);
}

#[test]
fn split_idea_makes_children_in_order_and_takes_any_number_from_two() {
    let (mut engine, _) = engine();
    let theme = engine.add_idea(None, "Rețele", "").unwrap();
    let kids = engine
        .split_idea(&theme.id, &["Teorie", "Date", "Experimente"])
        .unwrap();
    assert_eq!(kids.len(), 3);
    assert!(kids.iter().all(|k| k.parent_id.as_deref() == Some(theme.id.as_str())));
    assert!(kids.iter().all(|k| k.level == IdeaLevel::Subtheme));

    let listed: Vec<_> = engine.list_ideas(false).unwrap().into_iter().map(|i| i.title).collect();
    assert_eq!(
        listed,
        vec![DEFAULT_IDEA_TITLE, "Rețele", "Teorie", "Date", "Experimente"]
    );

    // A subtheme splits into topics; a topic cannot be split any further.
    let topics = engine.split_idea(&kids[0].id, &["a", "b", "c"]).unwrap();
    assert!(topics.iter().all(|t| t.level == IdeaLevel::Topic));
    assert!(matches!(
        engine.split_idea(&topics[0].id, &["x", "y", "z"]),
        Err(Error::MaxDepth)
    ));
    assert_eq!(count(&engine, "SELECT count(*) FROM idea"), 1 + 1 + 3 + 3);

    // Two is the least, and there is no upper limit: five or seven children are fine.
    assert!(engine.split_idea(&kids[1].id, &["only one"]).is_err());
    assert_eq!(engine.split_idea(&kids[1].id, &["1", "2"]).unwrap().len(), 2);
    let many: Vec<String> = (1..=7).map(|n| format!("Subiect {n}")).collect();
    assert_eq!(engine.split_idea(&kids[2].id, &many).unwrap().len(), 7);
}

#[test]
fn a_failed_split_leaves_nothing_behind() {
    let (mut engine, _) = engine();
    let theme = engine.add_idea(None, "Rețele", "").unwrap();
    let before = count(&engine, "SELECT count(*) FROM idea");

    // The second title is invalid, after the first child was already inserted.
    assert!(matches!(
        engine.split_idea(&theme.id, &["Bun", "  ", "Alt"]),
        Err(Error::EmptyTitle)
    ));
    assert_eq!(count(&engine, "SELECT count(*) FROM idea"), before);
}

#[test]
fn a_failed_task_creation_leaves_nothing_behind() {
    let (mut engine, _) = engine();
    let before_tasks = count(&engine, "SELECT count(*) FROM task");

    // The task row and the first link are written before the second idea turns out not to exist.
    let result = engine.add_task("Citește", &[DEFAULT_IDEA_ID, "missing"], None, None);
    assert!(matches!(result, Err(Error::NotFound { .. })));
    assert_eq!(count(&engine, "SELECT count(*) FROM task"), before_tasks);
    assert_eq!(count(&engine, "SELECT count(*) FROM task_idea"), 0);
}

#[test]
fn archiving_hides_an_idea_and_its_descendants() {
    let (mut engine, clock) = engine();
    let theme = engine.add_idea(None, "Vechi", "").unwrap();
    let sub = engine.add_idea(Some(&theme.id), "Sub", "").unwrap();
    clock.set(T1);
    let archived = engine.archive_idea(&theme.id).unwrap();
    assert_eq!(archived.archived_at.as_deref(), Some(T1));
    assert_eq!(engine.get_idea(&sub.id).unwrap().archived_at.as_deref(), Some(T1));

    let visible: Vec<_> = engine.list_ideas(false).unwrap().into_iter().map(|i| i.title).collect();
    assert_eq!(visible, vec![DEFAULT_IDEA_TITLE]);
    assert_eq!(engine.list_ideas(true).unwrap().len(), 3);
    // The starting idea can be archived too; a task without an idea then needs one named.
    engine.archive_idea(DEFAULT_IDEA_ID).unwrap();
    assert!(engine.list_ideas(false).unwrap().is_empty());
    assert!(matches!(
        engine.add_task("Citește", &[], None, None),
        Err(Error::LastIdeaLink)
    ));
    engine.unarchive_idea(DEFAULT_IDEA_ID).unwrap();
    assert!(engine.add_task("Citește", &[], None, None).is_ok());
}

#[test]
fn state_next_step_and_update() {
    let (mut engine, clock) = engine();
    let idea = engine.add_idea(None, "Rețele", "").unwrap();
    clock.set(T1);
    assert_eq!(
        engine.set_state(&idea.id, IdeaState::Paused).unwrap().state,
        IdeaState::Paused
    );
    assert_eq!(
        engine.set_next_step(&idea.id, "  Scrie schița  ").unwrap().next_step,
        "Scrie schița"
    );
    let updated = engine
        .update_idea(
            &idea.id,
            IdeaPatch {
                title: Some("Rețele noi".into()),
                description: Some("d".into()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(
        (updated.title.as_str(), updated.description.as_str()),
        ("Rețele noi", "d")
    );
    assert_eq!(updated.updated_at, T1);
    assert!(matches!(
        engine.set_state("nope", IdeaState::Done),
        Err(Error::NotFound { .. })
    ));
}

#[test]
fn journal_bumps_last_move_up_the_ancestor_chain() {
    let (mut engine, clock) = engine();
    let theme = engine.add_idea(None, "Tema", "").unwrap();
    let sub = engine.add_idea(Some(&theme.id), "Sub", "").unwrap();
    let topic = engine.add_idea(Some(&sub.id), "Topic", "").unwrap();
    let sibling = engine.add_idea(Some(&theme.id), "Frate", "").unwrap();

    clock.set(T1);
    engine
        .create_note(note_of("Am citit capitolul 2", &[&topic.id]))
        .unwrap();

    for id in [&topic.id, &sub.id, &theme.id] {
        assert_eq!(engine.get_idea(id).unwrap().last_move_at, T1);
    }
    assert_eq!(engine.get_idea(&sibling.id).unwrap().last_move_at, T0);
    assert_eq!(engine.get_idea(DEFAULT_IDEA_ID).unwrap().last_move_at, T0);
}

#[test]
fn a_task_always_has_an_idea() {
    let (mut engine, _) = engine();
    let idea = engine.add_idea(None, "Tema", "").unwrap();

    // No idea given: the default one is used.
    let loose = engine.add_task("Fără temă", &[], None, None).unwrap();
    assert_eq!(loose.idea_ids, vec![DEFAULT_IDEA_ID.to_string()]);

    let task = engine
        .add_task(
            "Cu temă",
            &[&idea.id, &idea.id],
            None,
            Some("  https://example.org/pr/1 "),
        )
        .unwrap();
    assert_eq!(task.idea_ids, vec![idea.id.clone()]);
    assert_eq!(task.code_link.as_deref(), Some("https://example.org/pr/1"));

    assert!(matches!(
        engine.unlink_task(&task.id, &idea.id),
        Err(Error::LastIdeaLink)
    ));

    let linked = engine.link_task(&task.id, DEFAULT_IDEA_ID).unwrap();
    assert_eq!(linked.idea_ids.len(), 2);
    let unlinked = engine.unlink_task(&task.id, &idea.id).unwrap();
    assert_eq!(unlinked.idea_ids, vec![DEFAULT_IDEA_ID.to_string()]);
    assert!(matches!(
        engine.unlink_task(&task.id, &idea.id),
        Err(Error::NotFound { .. })
    ));
    assert!(matches!(
        engine.unlink_task(&task.id, DEFAULT_IDEA_ID),
        Err(Error::LastIdeaLink)
    ));
}

#[test]
fn the_database_itself_refuses_to_orphan_a_task() {
    let (mut engine, _) = engine();
    let task = engine.add_task("T", &[], None, None).unwrap();

    let raw = engine
        .conn
        .execute("DELETE FROM task_idea WHERE task_id = ?1", [&task.id]);
    assert!(raw.is_err());
    assert_eq!(engine.get_task(&task.id).unwrap().idea_ids.len(), 1);

    // Deleting the whole task is fine and takes its links with it.
    engine.archive_task(&task.id).unwrap();
    engine.delete_task(&task.id).unwrap();
    assert_eq!(count(&engine, "SELECT count(*) FROM task_idea"), 0);
    assert!(matches!(engine.delete_task(&task.id), Err(Error::NotFound { .. })));
}

#[test]
fn complete_and_reopen_a_task() {
    let (mut engine, clock) = engine();
    let theme = engine.add_idea(None, "Tema", "").unwrap();
    let sub = engine.add_idea(Some(&theme.id), "Sub", "").unwrap();
    let task = engine.add_task("Rulează", &[&sub.id], None, None).unwrap();

    clock.set(T1);
    let done = engine.complete_task(&task.id).unwrap();
    assert_eq!(done.done_at.as_deref(), Some(T1));
    assert_eq!(engine.get_idea(&sub.id).unwrap().last_move_at, T1);
    assert_eq!(engine.get_idea(&theme.id).unwrap().last_move_at, T1);
    assert_eq!(engine.get_idea(DEFAULT_IDEA_ID).unwrap().last_move_at, T0);

    // Completing again keeps the first completion time.
    clock.set(T2);
    assert_eq!(engine.complete_task(&task.id).unwrap().done_at.as_deref(), Some(T1));
    assert_eq!(engine.get_idea(&sub.id).unwrap().last_move_at, T1);

    assert_eq!(engine.reopen_task(&task.id).unwrap().done_at, None);
}

#[test]
fn update_task_changes_and_clears_fields() {
    let (mut engine, _) = engine();
    let task = engine.add_task("T", &[], Some(day(2026, 3, 10)), Some("x")).unwrap();
    let changed = engine
        .update_task(
            &task.id,
            TaskPatch {
                title: Some("Nou".into()),
                due_date: Some(None),
                code_link: Some(None),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(changed.title, "Nou");
    assert_eq!(changed.due_date, None);
    assert_eq!(changed.code_link, None);
    assert!(matches!(engine.add_task(" ", &[], None, None), Err(Error::EmptyTitle)));
}

#[test]
fn overdue_and_due_filters_use_the_given_today() {
    let (mut engine, _) = engine();
    let late = engine.add_task("Întârziat", &[], Some(day(2026, 3, 1)), None).unwrap();
    let today = engine.add_task("Azi", &[], Some(day(2026, 3, 10)), None).unwrap();
    let later = engine
        .add_task("Mai târziu", &[], Some(day(2026, 3, 20)), None)
        .unwrap();
    let undated = engine.add_task("Fără dată", &[], None, None).unwrap();
    let late_done = engine.add_task("Gata", &[], Some(day(2026, 2, 1)), None).unwrap();
    engine.complete_task(&late_done.id).unwrap();

    let ids =
        |filter: TaskFilter| -> Vec<String> { engine.list_tasks(&filter).unwrap().into_iter().map(|t| t.id).collect() };

    // Overdue = open and due before today; due today is not overdue.
    let on_the_10th = ids(TaskFilter {
        overdue_on: Some(day(2026, 3, 10)),
        ..Default::default()
    });
    assert_eq!(on_the_10th, vec![late.id.clone()]);
    let on_the_11th = ids(TaskFilter {
        overdue_on: Some(day(2026, 3, 11)),
        ..Default::default()
    });
    assert_eq!(on_the_11th, vec![late.id.clone(), today.id.clone()]);

    // Open tasks come by due date with undated last.
    let open = ids(TaskFilter {
        done: Some(false),
        ..Default::default()
    });
    assert_eq!(
        open,
        vec![late.id.clone(), today.id.clone(), later.id.clone(), undated.id.clone()]
    );
    assert_eq!(
        ids(TaskFilter {
            done: Some(true),
            ..Default::default()
        }),
        vec![late_done.id.clone()]
    );
}

#[test]
fn task_filters_by_idea_with_descendants() {
    let (mut engine, _) = engine();
    let theme = engine.add_idea(None, "Tema", "").unwrap();
    let sub = engine.add_idea(Some(&theme.id), "Sub", "").unwrap();
    let other = engine.add_idea(None, "Altă temă", "").unwrap();
    let on_sub = engine.add_task("Pe sub", &[&sub.id], None, None).unwrap();
    let on_theme = engine.add_task("Pe temă", &[&theme.id], None, None).unwrap();
    engine.add_task("Pe alta", &[&other.id], None, None).unwrap();

    let ids =
        |filter: TaskFilter| -> Vec<String> { engine.list_tasks(&filter).unwrap().into_iter().map(|t| t.id).collect() };
    assert_eq!(
        ids(TaskFilter {
            idea_id: Some(theme.id.clone()),
            ..Default::default()
        }),
        vec![on_sub.id.clone(), on_theme.id.clone()]
    );
    assert_eq!(
        ids(TaskFilter {
            idea_id: Some(sub.id.clone()),
            ..Default::default()
        }),
        vec![on_sub.id.clone()]
    );
}

#[test]
fn ids_are_uuid_v7_and_dates_are_iso_text() {
    let (mut engine, _) = engine();
    let idea = engine.add_idea(None, "Tema", "").unwrap();
    let parsed = uuid::Uuid::parse_str(&idea.id).unwrap();
    assert_eq!(parsed.get_version_num(), 7);

    let task = engine.add_task("T", &[], Some(day(2026, 3, 9)), None).unwrap();
    let raw: String = engine
        .conn
        .query_row("SELECT due_date FROM task WHERE id = ?1", [&task.id], |r| r.get(0))
        .unwrap();
    assert_eq!(raw, "2026-03-09");
}

// ---------------------------------------------------------------------------------------------
// Step 2: articles, notes, trips, deadlines, search, today view, migration 0002.
// ---------------------------------------------------------------------------------------------

/// A note of one kind, under some ideas.
fn note_of(title: &str, idea_ids: &[&str]) -> NewNote {
    NewNote {
        title: title.to_string(),
        body: String::new(),
        date: None,
        idea_ids: idea_ids.iter().map(|s| s.to_string()).collect(),
        labels: Vec::new(),
    }
}

fn article(title: &str, idea_ids: &[&str]) -> NewNote {
    NewNote {
        labels: vec!["articol".to_string()],
        ..note_of(title, idea_ids)
    }
}

fn link_targets(note: &Note) -> Vec<(LinkKind, String)> {
    note.links
        .iter()
        .map(|l| (l.target_kind, l.target_id.clone()))
        .collect()
}

fn index_rows(engine: &Engine) -> i64 {
    count(engine, "SELECT count(*) FROM search_index")
}

#[test]
fn note_links_resolve_by_exact_title_ignoring_case() {
    let (mut engine, _) = engine();
    let art = engine.create_note(article("Garden Study", &[])).unwrap();
    let idea = engine.add_idea(None, "Învățare", "").unwrap();
    let other = engine.add_note("Plan", "").unwrap();

    let note = engine
        .add_note(
            "Idei",
            "Vezi [[garden study]], [[ÎNVĂȚARE]], [[Plan]] și [[Inexistent]].",
        )
        .unwrap();
    assert_eq!(
        link_targets(&note),
        vec![
            (LinkKind::Note, art.id.clone()),
            (LinkKind::Idea, idea.id.clone()),
            (LinkKind::Note, other.id.clone())
        ]
    );
    assert!(note.links.iter().all(|l| l.auto));
    assert_eq!(note.links[0].target_title.as_deref(), Some("Garden Study"));

    // Matching is by exact title: no diacritic folding, no partial titles.
    let near = engine.add_note("Aproape", "[[invatare]] [[Garden]] [[ ]]").unwrap();
    assert!(near.links.is_empty());
}

#[test]
fn note_links_are_resolved_again_when_the_note_is_saved() {
    let (mut engine, _) = engine();
    let art = engine.create_note(article("Garden Study", &[])).unwrap();
    let idea = engine.add_idea(None, "Difuzie", "").unwrap();
    let note = engine.add_note("N", "[[Garden Study]]").unwrap();
    assert_eq!(link_targets(&note), vec![(LinkKind::Note, art.id.clone())]);

    let note = engine
        .update_note(
            &note.id,
            NotePatch {
                body: Some("acum [[difuzie]]".into()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(link_targets(&note), vec![(LinkKind::Idea, idea.id.clone())]);

    // A target that appears later is picked up on the next save; a hand-made link survives every save.
    let task = engine.add_task("T", &[], None, None).unwrap();
    engine.link_note(&note.id, LinkKind::Task, &task.id).unwrap();
    let late = engine.add_idea(None, "Târziu", "").unwrap();
    let note = engine
        .update_note(
            &note.id,
            NotePatch {
                body: Some("[[Târziu]]".into()),
                ..Default::default()
            },
        )
        .unwrap();
    let kinds: Vec<_> = note
        .links
        .iter()
        .map(|l| (l.target_kind, l.target_id.clone(), l.auto))
        .collect();
    assert_eq!(
        kinds,
        vec![
            (LinkKind::Task, task.id.clone(), false),
            (LinkKind::Idea, late.id.clone(), true)
        ]
    );

    // An unreferenced title and a title-only edit change nothing about hand-made links.
    let note = engine
        .update_note(
            &note.id,
            NotePatch {
                title: Some("Nou".into()),
                body: Some(String::new()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(link_targets(&note), vec![(LinkKind::Task, task.id.clone())]);
}

#[test]
fn note_link_resolution_prefers_ideas_then_notes_and_skips_archived_and_itself() {
    let (mut engine, _) = engine();
    let art = engine.create_note(article("același", &[])).unwrap();
    let idea = engine.add_idea(None, "Același", "").unwrap();
    let note = engine.add_note("Eu", "[[Același]] [[Eu]]").unwrap();
    assert_eq!(link_targets(&note), vec![(LinkKind::Idea, idea.id.clone())]);
    let again = |engine: &mut Engine| {
        let patch = NotePatch {
            body: Some("[[Același]]".into()),
            ..Default::default()
        };
        link_targets(&engine.update_note(&note.id, patch).unwrap())
    };
    engine.archive_idea(&idea.id).unwrap();
    assert_eq!(again(&mut engine), vec![(LinkKind::Note, art.id.clone())]);
    engine.archive_note(&art.id).unwrap();
    assert!(again(&mut engine).is_empty());
}

#[test]
fn notes_link_by_hand_filter_and_archive() {
    let (mut engine, _) = engine();
    let idea = engine.add_idea(None, "Tema", "").unwrap();
    let art = engine.create_note(article("Paper", &[])).unwrap();
    let task = engine.add_task("T", &[], None, None).unwrap();
    let a = engine.add_note("A", "").unwrap();
    let b = engine.add_note("B", "").unwrap();

    engine.link_note(&a.id, LinkKind::Idea, &idea.id).unwrap();
    engine.link_note(&a.id, LinkKind::Note, &art.id).unwrap();
    let a = engine.link_note(&a.id, LinkKind::Task, &task.id).unwrap();
    engine.link_note(&a.id, LinkKind::Task, &task.id).unwrap(); // twice is harmless
    assert_eq!(engine.get_note(&a.id).unwrap().links.len(), 3);
    engine.link_note(&b.id, LinkKind::Idea, &idea.id).unwrap();

    assert!(matches!(
        engine.link_note(&a.id, LinkKind::Trip, "x"),
        Err(Error::InvalidInput(_))
    ));
    assert!(matches!(
        engine.link_note(&a.id, LinkKind::Idea, "nope"),
        Err(Error::NotFound { .. })
    ));
    assert!(matches!(
        engine.link_note(&a.id, LinkKind::Task, "nope"),
        Err(Error::NotFound { .. })
    ));
    assert!(matches!(
        engine.link_note("nope", LinkKind::Idea, &idea.id),
        Err(Error::NotFound { .. })
    ));

    let on = |engine: &Engine, kind, id: &str| -> Vec<String> {
        let filter = NoteFilter {
            linked_to: Some((kind, id.to_string())),
            ..Default::default()
        };
        engine
            .list_notes(&filter)
            .unwrap()
            .into_iter()
            .map(|n| n.title)
            .collect()
    };
    assert_eq!(on(&engine, LinkKind::Idea, &idea.id), vec!["B", "A"]); // the same day: most recently changed first
    assert_eq!(on(&engine, LinkKind::Task, &task.id), vec!["A"]);

    engine.unlink_note(&a.id, LinkKind::Idea, &idea.id).unwrap();
    assert_eq!(on(&engine, LinkKind::Idea, &idea.id), vec!["B"]);
    assert!(matches!(
        engine.unlink_note(&a.id, LinkKind::Idea, &idea.id),
        Err(Error::NotFound { .. })
    ));

    engine.archive_note(&b.id).unwrap();
    assert!(on(&engine, LinkKind::Idea, &idea.id).is_empty());
    assert_eq!(engine.list_notes(&NoteFilter::default()).unwrap().len(), 2);
    assert_eq!(
        engine
            .list_notes(&NoteFilter {
                include_archived: true,
                ..Default::default()
            })
            .unwrap()
            .len(),
        3
    );
    assert!(matches!(
        engine.link_note(&a.id, LinkKind::Note, &a.id),
        Err(Error::InvalidInput(_))
    ));
    assert!(matches!(engine.add_note("  ", "x"), Err(Error::EmptyTitle)));
}

#[test]
fn trips_with_costs_totals_and_preparation() {
    let (mut engine, _) = engine();
    let late = engine
        .add_trip(
            "Conferință",
            Some(day(2026, 6, 10)),
            Some(day(2026, 6, 12)),
            Some(day(2026, 5, 1)),
            " Early bird ",
        )
        .unwrap();
    let early = engine
        .add_trip("Atelier", Some(day(2026, 4, 1)), None, None, "")
        .unwrap();
    let undated = engine.add_trip("Cândva", None, None, None, "").unwrap();
    assert_eq!(late.deadline_label, "Early bird");
    let order: Vec<_> = engine.list_trips().unwrap().into_iter().map(|t| t.title).collect();
    assert_eq!(order, vec!["Atelier", "Conferință", "Cândva"]);
    let _ = (early, undated);

    assert!(matches!(
        engine.add_trip("Greșit", Some(day(2026, 6, 10)), Some(day(2026, 6, 9)), None, ""),
        Err(Error::TripEndsBeforeStart)
    ));
    assert!(matches!(
        engine.add_trip(" ", None, None, None, ""),
        Err(Error::EmptyTitle)
    ));

    // Totals are integer minor units per currency, never converted.
    assert!(engine.trip_totals(&late.id).unwrap().is_empty());
    let hotel = engine.add_trip_cost(&late.id, "Hotel", 45_050, "eur").unwrap();
    engine.add_trip_cost(&late.id, "Zbor", 12_000, " EUR ").unwrap();
    engine.add_trip_cost(&late.id, "Taxă", 90_000, "ron").unwrap();
    engine.add_trip_cost(&late.id, "Metrou", 5, "EUR").unwrap();
    let totals = engine.trip_totals(&late.id).unwrap();
    assert_eq!(
        totals,
        vec![
            CurrencyTotal {
                currency: "EUR".into(),
                amount_minor: 57_055
            },
            CurrencyTotal {
                currency: "RON".into(),
                amount_minor: 90_000
            }
        ]
    );
    engine.remove_trip_cost(&hotel.id).unwrap();
    assert_eq!(engine.trip_totals(&late.id).unwrap()[0].amount_minor, 12_005);
    assert!(matches!(
        engine.remove_trip_cost(&hotel.id),
        Err(Error::NotFound { .. })
    ));
    assert!(matches!(
        engine.add_trip_cost(&late.id, "x", -1, "EUR"),
        Err(Error::InvalidInput(_))
    ));
    assert!(matches!(
        engine.add_trip_cost(&late.id, "x", 1, " "),
        Err(Error::InvalidInput(_))
    ));
    assert!(matches!(
        engine.add_trip_cost("nope", "x", 1, "EUR"),
        Err(Error::NotFound { .. })
    ));

    let prep = engine.add_trip_prep(&late.id, "Pașaport").unwrap();
    engine.add_trip_prep(&late.id, "Poster").unwrap();
    assert!(engine.toggle_trip_prep(&prep.id).unwrap().done);
    assert!(!engine.toggle_trip_prep(&prep.id).unwrap().done);
    engine.toggle_trip_prep(&prep.id).unwrap();
    let trip = engine.get_trip(&late.id).unwrap();
    assert_eq!(trip.preps.iter().map(|p| p.done).collect::<Vec<_>>(), vec![true, false]);
    assert_eq!(trip.costs.len(), 3);
    engine.remove_trip_prep(&prep.id).unwrap();
    assert_eq!(engine.get_trip(&late.id).unwrap().preps.len(), 1);
    assert!(matches!(engine.remove_trip_prep(&prep.id), Err(Error::NotFound { .. })));
    assert!(matches!(engine.toggle_trip_prep("nope"), Err(Error::NotFound { .. })));
}

#[test]
fn update_trip_validates_dates_and_clears_fields() {
    let (mut engine, _) = engine();
    let trip = engine
        .add_trip(
            "T",
            Some(day(2026, 6, 10)),
            Some(day(2026, 6, 12)),
            Some(day(2026, 5, 1)),
            "x",
        )
        .unwrap();
    let changed = engine
        .update_trip(
            &trip.id,
            TripPatch {
                title: Some("Nou".into()),
                end_date: Some(None),
                deadline_date: Some(None),
                deadline_label: Some(String::new()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(
        (changed.title.as_str(), changed.end_date, changed.deadline_date),
        ("Nou", None, None)
    );

    // A bad edit is rolled back as a whole.
    let result = engine.update_trip(
        &trip.id,
        TripPatch {
            title: Some("Alt".into()),
            end_date: Some(Some(day(2026, 1, 1))),
            ..Default::default()
        },
    );
    assert!(matches!(result, Err(Error::TripEndsBeforeStart)));
    let unchanged = engine.get_trip(&trip.id).unwrap();
    assert_eq!((unchanged.title.as_str(), unchanged.end_date), ("Nou", None));
}

#[test]
fn upcoming_deadlines_mix_tasks_and_trips_by_date() {
    let (mut engine, _) = engine();
    let today = day(2026, 3, 10);
    let late = engine.add_task("Întârziat", &[], Some(day(2026, 2, 1)), None).unwrap();
    let due_today = engine.add_task("Azi", &[], Some(today), None).unwrap();
    let on_edge = engine.add_task("Ultima zi", &[], Some(day(2026, 3, 17)), None).unwrap();
    engine
        .add_task("Prea departe", &[], Some(day(2026, 3, 18)), None)
        .unwrap();
    engine.add_task("Fără dată", &[], None, None).unwrap();
    let finished = engine.add_task("Gata", &[], Some(day(2026, 3, 11)), None).unwrap();
    engine.complete_task(&finished.id).unwrap();
    let trip = engine
        .add_trip("Conferință", None, None, Some(today), "Înscriere")
        .unwrap();
    let soon = engine
        .add_trip("Atelier", None, None, Some(day(2026, 3, 12)), "Abstract")
        .unwrap();
    engine
        .add_trip("Trecut", None, None, Some(day(2026, 3, 9)), "")
        .unwrap();
    engine.add_trip("Fără termen", None, None, None, "").unwrap();

    let got = engine.upcoming_deadlines(today, 7).unwrap();
    let summary: Vec<_> = got.iter().map(|d| (d.kind, d.id.clone(), d.date, d.overdue)).collect();
    assert_eq!(
        summary,
        vec![
            (DeadlineKind::Task, late.id.clone(), day(2026, 2, 1), true),
            (DeadlineKind::Task, due_today.id.clone(), today, false),
            (DeadlineKind::Trip, trip.id.clone(), today, false),
            (DeadlineKind::Trip, soon.id.clone(), day(2026, 3, 12), false),
            (DeadlineKind::Task, on_edge.id.clone(), day(2026, 3, 17), false),
        ]
    );
    assert_eq!(got[2].detail, "Înscriere");
    assert_eq!(got[2].title, "Conferință");

    // A narrower window drops the later ones but never the overdue task.
    let narrow = engine.upcoming_deadlines(today, 0).unwrap();
    assert_eq!(narrow.len(), 3);
    assert!(narrow.iter().any(|d| d.id == late.id && d.overdue));
}

#[test]
fn search_ignores_case_and_diacritics() {
    let (mut engine, _) = engine();
    let idea = engine
        .add_idea(None, "Învățare automată", "Rețele neuronale și difuzie")
        .unwrap();
    let art = engine
        .create_note(NewNote {
            body: "Șerban, Țuțu\n\n## Problemă\nTremor".into(),
            ..article("Garden's little plan", &[])
        })
        .unwrap();
    let note = engine.add_note("Idei", "Ceva despre ȘTIINȚĂ").unwrap();
    let entry = engine.create_note(note_of("Difuzia converge", &[&idea.id])).unwrap();
    let task = engine
        .add_task("Scrie secțiunea despre GARDEN", &[], None, None)
        .unwrap();

    let kinds = |engine: &Engine, q: &str| -> Vec<(SearchKind, String)> {
        let mut hits: Vec<_> = engine.search(q).unwrap().into_iter().map(|h| (h.kind, h.id)).collect();
        hits.sort_by_key(|(k, id)| (k.as_str(), id.clone()));
        hits
    };
    assert_eq!(kinds(&engine, "invatare"), vec![(SearchKind::Idea, idea.id.clone())]);
    assert_eq!(
        kinds(&engine, "RETELE neuronale"),
        vec![(SearchKind::Idea, idea.id.clone())]
    );
    assert_eq!(
        kinds(&engine, "difuzie"),
        vec![(SearchKind::Idea, idea.id.clone())] // the journal entry says "Difuzia"; only the prefix "difuzi" reaches it
    );
    let prefix = kinds(&engine, "difuzi");
    assert_eq!(
        prefix,
        vec![
            (SearchKind::Idea, idea.id.clone()),
            (SearchKind::Note, entry.id.clone())
        ]
    );
    assert_eq!(
        kinds(&engine, "garden"),
        vec![(SearchKind::Note, art.id.clone()), (SearchKind::Task, task.id.clone())]
    );
    assert_eq!(kinds(&engine, "serban tutu"), vec![(SearchKind::Note, art.id.clone())]);
    assert_eq!(kinds(&engine, "stiinta"), vec![(SearchKind::Note, note.id.clone())]);
    assert_eq!(kinds(&engine, "ștință"), Vec::new()); // a typo, not a diacritics difference
    assert_eq!(kinds(&engine, "ȘTIINȚĂ"), vec![(SearchKind::Note, note.id.clone())]);

    let hit = &engine.search("tremor").unwrap()[0];
    assert_eq!(hit.title, "Garden's little plan");
    assert!(hit.snippet.contains("«Tremor»"), "snippet was {:?}", hit.snippet);
}

#[test]
fn search_survives_odd_input() {
    let (mut engine, _) = engine();
    engine.add_idea(None, "Rețele", "").unwrap();
    for query in [
        "",
        "   ",
        "\"",
        "AND OR NOT",
        "ret*",
        "NEAR(",
        "(((",
        "title:rețele",
        "-",
        "'",
    ] {
        let _ = engine.search(query).unwrap();
    }
    assert_eq!(engine.search("rețele").unwrap().len(), 1);
    // Column filters and operators are just words: nothing here is read as query syntax.
    assert!(engine.search("title:rețele").unwrap().is_empty());
    assert_eq!(engine.search("title rețele").unwrap().len(), 0);
}

#[test]
fn search_index_stays_in_sync_with_every_write() {
    let (mut engine, _) = engine();
    let ids =
        |engine: &Engine, q: &str| -> Vec<String> { engine.search(q).unwrap().into_iter().map(|h| h.id).collect() };
    let seed_rows = index_rows(&engine);
    assert_eq!(seed_rows, 1);

    let theme = engine.add_idea(None, "Cuvântalfa", "").unwrap();
    let sub = engine.add_idea(Some(&theme.id), "Subtema", "").unwrap();
    assert_eq!(ids(&engine, "cuvantalfa"), vec![theme.id.clone()]);

    // Updates replace the entry instead of adding one.
    engine
        .update_idea(
            &theme.id,
            IdeaPatch {
                title: Some("Cuvântbeta".into()),
                description: Some("descriere".into()),
                ..Default::default()
            },
        )
        .unwrap();
    assert!(ids(&engine, "cuvantalfa").is_empty());
    assert_eq!(ids(&engine, "cuvantbeta"), vec![theme.id.clone()]);
    engine.set_next_step(&theme.id, "Sună pe Gigel").unwrap();
    assert_eq!(ids(&engine, "gigel"), vec![theme.id.clone()]);

    // Archiving an idea removes it and everything below it from search.
    assert_eq!(ids(&engine, "subtema"), vec![sub.id.clone()]);
    engine.archive_idea(&theme.id).unwrap();
    assert!(ids(&engine, "cuvantbeta").is_empty());
    assert!(ids(&engine, "subtema").is_empty());
    assert_eq!(index_rows(&engine), seed_rows);

    // Articles and notes.
    let art = engine.create_note(article("Articolgamma", &[])).unwrap();
    engine
        .update_note(
            &art.id,
            NotePatch {
                title: Some("Articoldelta".into()),
                ..Default::default()
            },
        )
        .unwrap();
    assert!(ids(&engine, "articolgamma").is_empty());
    assert_eq!(ids(&engine, "articoldelta"), vec![art.id.clone()]);
    engine.archive_note(&art.id).unwrap();
    assert!(ids(&engine, "articoldelta").is_empty());

    let note = engine.add_note("Notaepsilon", "corp").unwrap();
    engine
        .update_note(
            &note.id,
            NotePatch {
                body: Some("corpzeta".into()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(ids(&engine, "corpzeta"), vec![note.id.clone()]);
    assert!(ids(&engine, "corp ").len() <= 1);
    engine.archive_note(&note.id).unwrap();
    assert!(ids(&engine, "notaepsilon").is_empty());

    // Journal notes and tasks, including deletes.
    let entry = engine.create_note(note_of("Jurnaleta", &[DEFAULT_IDEA_ID])).unwrap();
    let task = engine
        .add_task("Taskteta", &[], None, Some("https://x.org/iota"))
        .unwrap();
    assert_eq!(ids(&engine, "jurnaleta"), vec![entry.id.clone()]);
    engine
        .update_task(
            &task.id,
            TaskPatch {
                title: Some("Taskiota".into()),
                ..Default::default()
            },
        )
        .unwrap();
    assert!(ids(&engine, "taskteta").is_empty());
    assert_eq!(ids(&engine, "taskiota"), vec![task.id.clone()]);
    engine.complete_task(&task.id).unwrap();
    assert_eq!(ids(&engine, "taskiota"), vec![task.id.clone()]); // done tasks stay searchable
    engine.archive_task(&task.id).unwrap();
    engine.delete_task(&task.id).unwrap();
    engine.archive_note(&entry.id).unwrap();
    engine.delete_note(&entry.id).unwrap();
    assert!(ids(&engine, "taskiota").is_empty());
    assert!(ids(&engine, "jurnaleta").is_empty());
    assert_eq!(index_rows(&engine), seed_rows);
}

#[test]
fn failed_step_2_operations_leave_nothing_behind() {
    let (mut engine, _) = engine();
    let rows = index_rows(&engine);

    // The article and its index entry exist when the second idea turns out to be missing.
    let result = engine.create_note(article("Fantomă", &[DEFAULT_IDEA_ID, "missing"]));
    assert!(matches!(result, Err(Error::NotFound { .. })));
    assert_eq!(count(&engine, "SELECT count(*) FROM note"), 0);
    assert_eq!(count(&engine, "SELECT count(*) FROM note_link"), 0);
    assert_eq!(index_rows(&engine), rows);
    assert_eq!(engine.get_idea(DEFAULT_IDEA_ID).unwrap().last_move_at, T0);

    // A cost for a trip that does not exist is not stored.
    assert!(engine.add_trip_cost("missing", "x", 1, "EUR").is_err());
    assert_eq!(count(&engine, "SELECT count(*) FROM trip_cost"), 0);
}

#[test]
fn today_overview_flags_stale_ideas_at_exactly_30_days() {
    let (mut engine, clock) = engine();
    clock.set("2026-03-01T10:00:00Z");
    let quiet = engine.add_idea(None, "Liniștită", "").unwrap();
    clock.set("2026-03-05T12:00:00Z");
    let fresh = engine.add_idea(None, "Proaspătă", "").unwrap();
    let paused = engine.add_idea(None, "Pauză", "").unwrap();
    engine.set_state(&paused.id, IdeaState::Paused).unwrap();
    let done = engine.add_idea(None, "Gata", "").unwrap();
    engine.set_state(&done.id, IdeaState::Done).unwrap();
    let archived = engine.add_idea(None, "Arhivată", "").unwrap();
    engine.archive_idea(&archived.id).unwrap();

    let activity = |engine: &Engine, today: NaiveDate| -> Vec<(String, i64, bool)> {
        engine
            .today_overview(today)
            .unwrap()
            .ideas
            .into_iter()
            .map(|a| (a.idea.title, a.days_since_move, a.stale))
            .collect()
    };
    // 2026-03-01 + 29 days: not stale yet. + 30 days: stale. The seed idea moved at T0 (03-01) like `quiet`.
    let before = activity(&engine, day(2026, 3, 30));
    assert_eq!(
        before.iter().find(|a| a.0 == "Liniștită").unwrap(),
        &("Liniștită".to_string(), 29, false)
    );
    let on_the_day = activity(&engine, day(2026, 3, 31));
    assert_eq!(
        on_the_day.iter().find(|a| a.0 == "Liniștită").unwrap(),
        &("Liniștită".to_string(), 30, true)
    );
    assert_eq!(
        on_the_day.iter().find(|a| a.0 == "Proaspătă").unwrap(),
        &("Proaspătă".to_string(), 26, false)
    );

    // Only active ideas, the quietest first (the seed idea and "Liniștită" share the earliest time).
    let titles: Vec<_> = on_the_day.iter().map(|a| a.0.as_str()).collect();
    assert_eq!(titles, vec![DEFAULT_IDEA_TITLE, "Liniștită", "Proaspătă"]);
    let _ = fresh;

    // Moving the idea clears the flag.
    clock.set("2026-03-31T08:00:00Z");
    engine.create_note(note_of("Din nou la lucru", &[&quiet.id])).unwrap();
    let after = activity(&engine, day(2026, 3, 31));
    assert!(!after.iter().find(|a| a.0 == "Liniștită").unwrap().2);
}

#[test]
fn today_overview_lists_due_soon_tasks_and_trips_and_the_quiet_ideas() {
    let (mut engine, _) = engine();
    engine.add_task("A mea", &[], Some(day(2026, 3, 12)), None).unwrap();
    engine.add_task("Departe", &[], Some(day(2026, 4, 12)), None).unwrap();
    engine.add_trip("Trip", None, None, Some(day(2026, 3, 11)), "").unwrap();
    let overview = engine.today_overview(day(2026, 3, 10)).unwrap();
    let due: Vec<_> = overview.due_soon.iter().map(|d| d.title.as_str()).collect();
    assert_eq!(due, vec!["Trip", "A mea"]);
    assert!(!overview.ideas.is_empty());
}

#[test]
fn migration_0002_upgrades_a_database_seeded_at_version_1() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old.db");

    // Build the database exactly as version 1 of the program left it, with data in it.
    {
        let mut conn = rusqlite::Connection::open(&path).unwrap();
        crate::db::configure(&conn).unwrap();
        crate::db::migrate_to(&mut conn, T0, 1).unwrap();
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(version, 1);
        conn.execute_batch(&format!(
            "INSERT INTO idea (id, title, description, last_move_at, source, verified, created_at, updated_at)
               VALUES ('i1', 'Vechea idee', 'despre rețele', '{T0}', 'user', 1, '{T0}', '{T0}');
             INSERT INTO journal_entry (id, idea_id, date, kind, text, source, verified, created_at, updated_at)
               VALUES ('j1', 'i1', '2026-03-01', 'done', 'Intrare veche', 'assistant', 0, '{T0}', '{T0}');
             INSERT INTO task (id, title, kind, source, verified, created_at, updated_at)
               VALUES ('t1', 'Task vechi', 'code', 'user', 1, '{T0}', '{T0}');
             INSERT INTO task_idea (task_id, idea_id) VALUES ('t1', 'i1');
             INSERT INTO article (id, title, source, verified, created_at, updated_at)
               VALUES ('a1', 'Articol vechi', 'assistant', 0, '{T0}', '{T0}');
             INSERT INTO note (id, title, body, created_at, updated_at)
               VALUES ('n1', 'Nota veche', 'corp', '{T0}', '{T0}');
             INSERT INTO note_link (note_id, target_kind, target_id) VALUES ('n1', 'idea', 'i1');"
        ))
        .unwrap();
    }

    let clock = TestClock::new(T1);
    let mut engine = Engine::open_with_clock(Some(&path), clock.clock()).unwrap();
    assert_eq!(count(&engine, "PRAGMA user_version"), SCHEMA_VERSION);

    // Nothing was lost, and what the new version needs is there.
    assert_eq!(count(&engine, "SELECT count(*) FROM idea"), 2);
    assert_eq!(engine.get_task("t1").unwrap().idea_ids, vec!["i1".to_string()]);
    assert_eq!(engine.get_note("a1").unwrap().archived_at, None);
    let note = engine.get_note("n1").unwrap();
    assert_eq!(note.links.len(), 1);
    assert_eq!((note.links[0].target_kind, note.links[0].auto), (LinkKind::Idea, false));
    assert_eq!(note.links[0].target_title.as_deref(), Some("Vechea idee"));

    // Rows from before the upgrade are searchable straight away, seed idea included.
    let found =
        |engine: &Engine, q: &str| -> Vec<String> { engine.search(q).unwrap().into_iter().map(|h| h.id).collect() };
    assert_eq!(found(&engine, "retele"), vec!["i1".to_string()]);
    assert_eq!(found(&engine, "intrare"), vec!["j1".to_string()]);
    assert_eq!(found(&engine, "vechi").len(), 2); // the task and the article
    assert_eq!(found(&engine, "general"), vec![DEFAULT_IDEA_ID.to_string()]);

    // The new tables work: notes can point at notes, articles can be archived.
    let fresh = engine
        .add_note("Nouă", "vezi [[Nota veche]] și [[Vechea idee]]")
        .unwrap();
    assert_eq!(
        link_targets(&fresh),
        vec![(LinkKind::Note, "n1".to_string()), (LinkKind::Idea, "i1".to_string())]
    );
    engine.archive_note("a1").unwrap();
    assert!(found(&engine, "articol").is_empty());

    // Opening it once more changes nothing.
    drop(engine);
    let again = Engine::open(&path).unwrap();
    assert_eq!(count(&again, "PRAGMA user_version"), SCHEMA_VERSION);
    // The note's own link, the two just written, and the journal entry's idea.
    assert_eq!(count(&again, "SELECT count(*) FROM note_link"), 4);
}

#[test]
fn unarchive_restores_what_archiving_took_along() {
    let (mut engine, clock) = engine();
    let theme = engine.add_idea(None, "Tema", "").unwrap();
    let old = engine.add_idea(Some(&theme.id), "Arhivată de mult", "").unwrap();
    let sub = engine.add_idea(Some(&theme.id), "Sub", "").unwrap();
    clock.set(T1);
    engine.archive_idea(&old.id).unwrap();
    clock.set(T2);
    engine.archive_idea(&theme.id).unwrap();
    assert_eq!(engine.list_ideas(false).unwrap().len(), 1);

    // A child cannot come back while its parent is still archived.
    assert!(matches!(engine.unarchive_idea(&sub.id), Err(Error::ParentArchived)));

    let back = engine.unarchive_idea(&theme.id).unwrap();
    assert_eq!(back.archived_at, None);
    assert_eq!(engine.get_idea(&sub.id).unwrap().archived_at, None);
    assert_eq!(engine.get_idea(&old.id).unwrap().archived_at.as_deref(), Some(T1));
    assert_eq!(engine.search("tema").unwrap().len(), 1);
    assert_eq!(engine.unarchive_idea(&theme.id).unwrap().archived_at, None); // already back: no change
}

#[test]
fn backup_makes_a_readable_copy() {
    let dir = tempfile::tempdir().unwrap();
    let (mut engine, _) = engine();
    engine.add_idea(None, "Din copie", "").unwrap();
    let copy = dir.path().join("copy.db");
    engine.backup_to(&copy).unwrap();
    assert!(engine.backup_to(&copy).is_err()); // never overwrites

    let restored = Engine::open(&copy).unwrap();
    assert!(restored
        .list_ideas(false)
        .unwrap()
        .iter()
        .any(|i| i.title == "Din copie"));
}

#[test]
fn data_version_changes_only_when_another_connection_writes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("shared.db");
    let mut mine = Engine::open(&path).unwrap();
    let mut other = Engine::open(&path).unwrap();

    let before = mine.data_version().unwrap();
    mine.add_idea(None, "Din partea mea", "").unwrap();
    assert_eq!(mine.data_version().unwrap(), before, "own writes do not count");

    other.add_idea(None, "Din alt proces", "").unwrap();
    assert_ne!(mine.data_version().unwrap(), before);
    assert!(mine
        .list_ideas(false)
        .unwrap()
        .iter()
        .any(|i| i.title == "Din alt proces"));
}

// Step 5: notes, trips, trip costs and preparation items carry their source (migration 0003).

#[test]
fn migration_0003_upgrades_a_database_seeded_at_version_2() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v2.db");
    {
        let mut conn = rusqlite::Connection::open(&path).unwrap();
        crate::db::configure(&conn).unwrap();
        crate::db::migrate_to(&mut conn, T0, 2).unwrap();
        conn.execute_batch(&format!(
            "INSERT INTO note (id, title, body, created_at, updated_at) VALUES ('n1', 'Nota veche', 'corp', '{T0}', '{T0}');
             INSERT INTO trip (id, title, created_at, updated_at) VALUES ('t1', 'Deplasare veche', '{T0}', '{T0}');
             INSERT INTO trip_cost (id, trip_id, label, amount_minor, currency) VALUES ('c1', 't1', 'Bilet', 12345, 'EUR');
             INSERT INTO trip_prep (id, trip_id, label, done) VALUES ('p1', 't1', 'Viza', 1);"
        ))
        .unwrap();
    }
    let mut engine = Engine::open_with_clock(Some(&path), TestClock::new(T1).clock()).unwrap();
    assert_eq!(count(&engine, "PRAGMA user_version"), SCHEMA_VERSION);
    assert_eq!(SCHEMA_VERSION, 16);

    // Old rows are the user's own; nothing was lost.
    let note = engine.get_note("n1").unwrap();
    assert_eq!((note.source, note.body.as_str()), (Source::User, "corp"));
    let trip = engine.get_trip("t1").unwrap();
    assert_eq!(trip.source, Source::User);
    assert_eq!(
        (trip.costs[0].source, trip.costs[0].amount_minor),
        (Source::User, 12345)
    );
    assert_eq!((trip.preps[0].source, trip.preps[0].done), (Source::User, true));
    // The new columns are used from here on.
    let mut assistant = Engine::open_with_clock(Some(&path), TestClock::new(T1).clock())
        .unwrap()
        .with_source(Source::Assistant);
    assert_eq!(assistant.add_note("Nouă", "").unwrap().source, Source::Assistant);
    drop(assistant);
    engine.add_note("A mea", "").unwrap();

    drop(engine);
    let again = Engine::open(&path).unwrap();
    assert_eq!(count(&again, "PRAGMA user_version"), SCHEMA_VERSION);
    assert_eq!(count(&again, "SELECT count(*) FROM note"), 3);
}

#[test]
fn archived_items_come_back_and_are_deleted_only_from_the_archive() {
    let (mut engine, _) = engine();
    let idea = engine.add_idea(None, "Rețele", "").unwrap();
    let sub = engine.add_idea(Some(&idea.id), "Teorie", "").unwrap();
    let keeps = engine
        .add_task("Are alt idee", &[&sub.id, DEFAULT_IDEA_ID], None, None)
        .unwrap();
    let only = engine.add_task("Doar aici", &[&sub.id], None, None).unwrap();
    let art = engine.create_note(article("A", &[&sub.id])).unwrap();
    let note = engine.add_note("N", "text").unwrap();
    let trip = engine.add_trip("Conferință", None, None, None, "").unwrap();

    // Nothing is deleted before it is archived.
    for result in [
        engine.delete_idea(&idea.id),
        engine.delete_note(&art.id),
        engine.delete_note(&note.id),
        engine.delete_trip(&trip.id),
    ] {
        assert!(matches!(result, Err(Error::InvalidInput(_))));
    }

    // Archived tasks and trips leave the lists; restoring brings them back.
    engine.archive_task(&only.id).unwrap();
    engine.archive_trip(&trip.id).unwrap();
    assert!(engine
        .list_tasks(&TaskFilter::default())
        .unwrap()
        .iter()
        .all(|t| t.id != only.id));
    assert!(engine.list_trips().unwrap().is_empty());
    assert_eq!(engine.list_archived_trips().unwrap().len(), 1);
    let all = TaskFilter {
        include_archived: true,
        ..Default::default()
    };
    assert!(engine.list_tasks(&all).unwrap().iter().any(|t| t.id == only.id));
    engine.unarchive_task(&only.id).unwrap();
    engine.unarchive_trip(&trip.id).unwrap();
    assert_eq!(engine.list_trips().unwrap().len(), 1);

    // Articles and notes: archive, restore, archive again, delete.
    engine.archive_note(&art.id).unwrap();
    engine.unarchive_note(&art.id).unwrap();
    assert!(engine.get_note(&art.id).unwrap().archived_at.is_none());
    engine.archive_note(&art.id).unwrap();
    engine.delete_note(&art.id).unwrap();
    assert!(engine.get_note(&art.id).is_err());
    engine.archive_note(&note.id).unwrap();
    engine.delete_note(&note.id).unwrap();
    engine.archive_trip(&trip.id).unwrap();
    engine.delete_trip(&trip.id).unwrap();
    assert!(engine.list_archived_trips().unwrap().is_empty());

    // An idea cannot go while a task would be left without any idea.
    engine.archive_idea(&idea.id).unwrap();
    assert!(matches!(engine.delete_idea(&idea.id), Err(Error::IdeaHasTasks)));
    engine.archive_task(&only.id).unwrap();
    engine.delete_task(&only.id).unwrap();
    engine.delete_idea(&idea.id).unwrap();
    assert!(engine.get_idea(&idea.id).is_err());
    assert!(engine.get_idea(&sub.id).is_err());
    assert_eq!(
        engine.get_task(&keeps.id).unwrap().idea_ids,
        vec![DEFAULT_IDEA_ID.to_string()]
    );
}

#[test]
fn migration_0005_allows_a_rejected_idea_and_keeps_every_row() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v4.db");
    {
        let mut conn = rusqlite::Connection::open(&path).unwrap();
        crate::db::configure(&conn).unwrap();
        crate::db::migrate_to(&mut conn, T0, 4).unwrap();
        conn.execute_batch(&format!(
            "INSERT INTO idea (id, parent_id, title, state, last_move_at, created_at, updated_at)
             VALUES ('i1', NULL, 'Veche', 'paused', '{T0}', '{T0}', '{T0}');"
        ))
        .unwrap();
        let refused = conn.execute("UPDATE idea SET state = 'rejected' WHERE id = 'i1'", []);
        assert!(refused.is_err(), "version 4 has no rejected state");
    }
    let mut engine = Engine::open_with_clock(Some(&path), TestClock::new(T1).clock()).unwrap();
    assert_eq!(count(&engine, "PRAGMA user_version"), SCHEMA_VERSION);
    let old = engine.get_idea("i1").unwrap();
    assert_eq!((old.title.as_str(), old.state), ("Veche", IdeaState::Paused));
    let now = engine.set_state("i1", IdeaState::Rejected).unwrap();
    assert_eq!(now.state, IdeaState::Rejected);
    let check: String = engine
        .conn
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .unwrap();
    assert_eq!(check, "ok");
    let fk: i64 = engine
        .conn
        .query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| r.get(0))
        .unwrap();
    assert_eq!(fk, 0);
    // The default idea and a fresh database get the same schema.
    let fresh = Engine::open(dir.path().join("fresh.db")).unwrap();
    fresh.conn.execute("UPDATE idea SET state = 'rejected'", []).unwrap();
}

#[test]
fn attachments_are_references_that_follow_their_owner() {
    let (mut engine, _) = engine();
    let idea = engine.add_idea(None, "Tema", "").unwrap();
    let entry = engine.create_note(note_of("Rezultat", &[&idea.id])).unwrap();

    let file = engine
        .add_attachment(
            AttachmentTarget::Idea,
            &idea.id,
            AttachmentKind::File,
            "",
            &abs("/Users/ana/date/rezultate.csv"),
        )
        .unwrap();
    assert_eq!(file.title.as_str(), "rezultate.csv");
    let link = engine
        .add_attachment(
            AttachmentTarget::Note,
            &entry.id,
            AttachmentKind::Link,
            "",
            "https://example.org/paper/1",
        )
        .unwrap();
    assert_eq!(link.title, "example.org");
    assert_eq!(
        engine.list_attachments(AttachmentTarget::Idea, &idea.id).unwrap(),
        vec![file.clone()]
    );

    // Only web addresses are links; empty input is refused; an unknown owner is refused.
    for bad in ["file:///etc/passwd", "javascript:alert(1)", "https://", "ftp://x"] {
        let r = engine.add_attachment(AttachmentTarget::Idea, &idea.id, AttachmentKind::Link, "x", bad);
        assert!(r.is_err(), "{bad}");
    }
    assert!(engine
        .add_attachment(AttachmentTarget::Idea, &idea.id, AttachmentKind::File, "x", "  ")
        .is_err());
    // A file is a full local path: no relative paths, no network shares.
    for bad in [
        "date/x.csv",
        "//server/share/x.csv",
        "\\\\server\\share\\x.csv",
        "~/x.csv",
    ] {
        let r = engine.add_attachment(AttachmentTarget::Idea, &idea.id, AttachmentKind::File, "x", bad);
        assert!(r.is_err(), "{bad}");
    }
    assert!(engine
        .add_attachment(AttachmentTarget::Idea, "nope", AttachmentKind::File, "x", &abs("/a"))
        .is_err());

    // What the assistant attaches is marked as its own; attachments need no confirming.
    let mut assistant = Engine::open_in_memory().unwrap().with_source(Source::Assistant);
    let a_idea = assistant.add_idea(None, "A", "").unwrap();
    let a = assistant
        .add_attachment(
            AttachmentTarget::Idea,
            &a_idea.id,
            AttachmentKind::Link,
            "Doc",
            "https://a.b/c",
        )
        .unwrap();
    assert_eq!(a.source, Source::Assistant);

    // Removing the reference touches nothing else; deleting the entry takes its attachments along.
    engine.delete_attachment(&file.id).unwrap();
    assert!(engine
        .list_attachments(AttachmentTarget::Idea, &idea.id)
        .unwrap()
        .is_empty());
    engine.archive_note(&entry.id).unwrap();
    engine.delete_note(&entry.id).unwrap();
    assert!(engine
        .list_attachments(AttachmentTarget::Note, &entry.id)
        .unwrap()
        .is_empty());
}

#[test]
fn migration_0006_keeps_a_version_5_database_whole() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v5.db");
    {
        let mut conn = rusqlite::Connection::open(&path).unwrap();
        crate::db::configure(&conn).unwrap();
        crate::db::migrate_to(&mut conn, T0, 5).unwrap();
        conn.execute_batch(&format!(
            "INSERT INTO idea (id, parent_id, title, last_move_at, created_at, updated_at)
             VALUES ('i1', NULL, 'Veche', '{T0}', '{T0}', '{T0}');
             INSERT INTO journal_entry (id, idea_id, date, kind, text, created_at, updated_at)
             VALUES ('j1', 'i1', '2026-01-01', 'done', 'Text', '{T0}', '{T0}');"
        ))
        .unwrap();
    }
    let mut engine = Engine::open_with_clock(Some(&path), TestClock::new(T1).clock()).unwrap();
    assert_eq!(count(&engine, "PRAGMA user_version"), SCHEMA_VERSION);
    assert_eq!(engine.get_note("j1").unwrap().title, "Text");
    engine
        .add_attachment(AttachmentTarget::Note, "j1", AttachmentKind::File, "", &abs("/x/y.pdf"))
        .unwrap();
}

#[test]
fn migration_0007_keeps_a_version_6_database_whole() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v6.db");
    {
        let mut conn = rusqlite::Connection::open(&path).unwrap();
        crate::db::configure(&conn).unwrap();
        crate::db::migrate_to(&mut conn, T0, 6).unwrap();
        conn.execute_batch(&format!(
            "INSERT INTO idea (id, parent_id, title, last_move_at, created_at, updated_at)
             VALUES ('i1', NULL, 'Veche', '{T0}', '{T0}', '{T0}');
             INSERT INTO attachment (id, target_kind, target_id, kind, title, location, created_at, updated_at)
             VALUES ('a1', 'idea', 'i1', 'link', 'L', 'https://x.y', '{T0}', '{T0}');"
        ))
        .unwrap();
    }
    let mut engine = Engine::open_with_clock(Some(&path), TestClock::new(T1).clock()).unwrap();
    assert_eq!(count(&engine, "PRAGMA user_version"), SCHEMA_VERSION);
    assert_eq!(engine.list_attachments(AttachmentTarget::Idea, "i1").unwrap().len(), 1);
    engine.create_note(note_of("E", &["i1"])).unwrap();
}

#[test]
fn an_idea_can_have_several_parents_without_loops_or_a_fourth_level() {
    let (mut engine, _) = engine();
    let a = engine.add_idea(None, "Tema A", "").unwrap();
    let b = engine.add_idea(None, "Tema B", "").unwrap();
    let sub = engine.add_idea(Some(&a.id), "Subtemă", "").unwrap();
    let topic = engine.add_idea(Some(&sub.id), "Subiect", "").unwrap();

    // The subtheme (with its topic below) goes under theme B too.
    engine.link_idea_parent(&sub.id, &b.id).unwrap();
    assert_eq!(engine.list_idea_links().unwrap(), vec![(sub.id.clone(), b.id.clone())]);
    // Not twice, not under itself, not under its own descendant, not under its first parent again.
    assert!(engine.link_idea_parent(&sub.id, &b.id).is_err());
    assert!(engine.link_idea_parent(&sub.id, &sub.id).is_err());
    assert!(engine.link_idea_parent(&sub.id, &topic.id).is_err());
    assert!(engine.link_idea_parent(&sub.id, &a.id).is_err());
    // A theme with a subtheme and a topic below cannot go under anything.
    assert!(engine.link_idea_parent(&a.id, &b.id).is_err());
    // The subtheme under a subtheme would put the topic on a fourth level.
    let other = engine.add_idea(Some(&b.id), "Altă subtemă", "").unwrap();
    assert!(matches!(
        engine.link_idea_parent(&sub.id, &other.id),
        Err(Error::MaxDepth)
    ));
    // A topic can go under another subtheme.
    engine.link_idea_parent(&topic.id, &other.id).unwrap();
    // Adding a child below a place where it would be too deep is refused too.
    assert!(engine.add_idea(Some(&topic.id), "Prea adânc", "").is_err());

    engine.unlink_idea_parent(&topic.id, &other.id).unwrap();
    assert!(engine.unlink_idea_parent(&topic.id, &other.id).is_err());
    assert_eq!(engine.list_idea_links().unwrap().len(), 1);
}

#[test]
fn migration_0008_keeps_a_version_7_database_whole() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v7.db");
    {
        let mut conn = rusqlite::Connection::open(&path).unwrap();
        crate::db::configure(&conn).unwrap();
        crate::db::migrate_to(&mut conn, T0, 7).unwrap();
        conn.execute_batch(&format!(
            "INSERT INTO idea (id, parent_id, title, last_move_at, created_at, updated_at)
             VALUES ('t', NULL, 'Tema', '{T0}', '{T0}', '{T0}'), ('s', 't', 'Sub', '{T0}', '{T0}', '{T0}');"
        ))
        .unwrap();
    }
    let mut engine = Engine::open_with_clock(Some(&path), TestClock::new(T1).clock()).unwrap();
    assert_eq!(count(&engine, "PRAGMA user_version"), SCHEMA_VERSION);
    let tree = engine.list_ideas(false).unwrap();
    assert_eq!(tree.iter().filter(|i| i.title == "Sub").count(), 1);
    assert!(engine.list_idea_links().unwrap().is_empty());
    let other = engine.add_idea(None, "Alta", "").unwrap();
    engine.link_idea_parent("s", &other.id).unwrap();
}

#[test]
fn a_task_has_a_priority_that_orders_it_within_a_day() {
    let (mut engine, _) = engine();
    let idea = engine.add_idea(None, "Tema", "").unwrap();
    let day = chrono::NaiveDate::from_ymd_opt(2026, 3, 10);
    let first = engine.add_task("Prima", &[&idea.id], day, None).unwrap();
    let second = engine.add_task("A doua", &[&idea.id], day, None).unwrap();
    assert_eq!(first.priority, TaskPriority::Medium);
    engine
        .update_task(
            &second.id,
            TaskPatch {
                priority: Some(TaskPriority::High),
                ..Default::default()
            },
        )
        .unwrap();
    let titles: Vec<String> = engine
        .list_tasks(&TaskFilter::default())
        .unwrap()
        .into_iter()
        .map(|t| t.title)
        .collect();
    assert_eq!(titles, vec!["A doua", "Prima"]);
}

#[test]
fn migration_0009_makes_every_old_task_medium() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v8.db");
    {
        let mut conn = rusqlite::Connection::open(&path).unwrap();
        crate::db::configure(&conn).unwrap();
        crate::db::migrate_to(&mut conn, T0, 8).unwrap();
        conn.execute_batch(&format!(
            "INSERT INTO task (id, title, kind, source, verified, created_at, updated_at)
             VALUES ('k', 'Veche', 'admin', 'user', 1, '{T0}', '{T0}');"
        ))
        .unwrap();
    }
    let engine = Engine::open_with_clock(Some(&path), TestClock::new(T1).clock()).unwrap();
    assert_eq!(engine.get_task("k").unwrap().priority, TaskPriority::Medium);
}

/// A full local path that is absolute on this platform too (on Windows it needs a drive).
fn abs(path: &str) -> String {
    if cfg!(windows) {
        format!("C:{path}")
    } else {
        path.to_string()
    }
}

#[test]
fn migration_0010_keeps_a_version_9_database_whole() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v9.db");
    {
        let mut conn = rusqlite::Connection::open(&path).unwrap();
        crate::db::configure(&conn).unwrap();
        crate::db::migrate_to(&mut conn, T0, 9).unwrap();
        conn.execute_batch(&format!(
            "INSERT INTO article (id, title, source, verified, created_at, updated_at)
             VALUES ('a', 'Veche', 'user', 1, '{T0}', '{T0}');"
        ))
        .unwrap();
    }
    let engine = Engine::open_with_clock(Some(&path), TestClock::new(T1).clock()).unwrap();
    let art = engine.get_note("a").unwrap();
    assert_eq!((art.title.as_str(), art.labels[0].as_str()), ("Veche", "articol"));
}

#[test]
fn migration_0011_keeps_a_version_10_database_whole() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v10.db");
    {
        let mut conn = rusqlite::Connection::open(&path).unwrap();
        crate::db::configure(&conn).unwrap();
        crate::db::migrate_to(&mut conn, T0, 10).unwrap();
        conn.execute_batch(&format!(
            "INSERT INTO experiment (id, title, date, state, source, created_at, updated_at)
             VALUES ('x', 'Veche', '2026-03-01', 'done', 'user', '{T0}', '{T0}');"
        ))
        .unwrap();
    }
    let engine = Engine::open_with_clock(Some(&path), TestClock::new(T1).clock()).unwrap();
    let old = engine.get_note("x").unwrap();
    assert_eq!((old.title.as_str(), old.date), ("Veche", day(2026, 3, 1)));
}

#[test]
fn activities_list_what_was_done_in_a_period_with_a_report_category() {
    let (mut engine, clock) = engine();
    let idea = engine.add_idea(None, "Teză", "").unwrap();

    // A finished task with a category, one without, and one not finished yet.
    let paper = engine.add_task("Trimite articolul", &[&idea.id], None, None).unwrap();
    engine
        .update_task(
            &paper.id,
            TaskPatch {
                report_category: Some(Some(ReportCategory::Publication)),
                ..Default::default()
            },
        )
        .unwrap();
    let plain = engine.add_task("Fără categorie", &[], None, None).unwrap();
    engine.complete_task(&plain.id).unwrap();
    let open = engine.add_task("Neterminat", &[], None, None).unwrap();
    engine
        .update_task(
            &open.id,
            TaskPatch {
                report_category: Some(Some(ReportCategory::Teaching)),
                ..Default::default()
            },
        )
        .unwrap();
    clock.set(T1);
    engine.complete_task(&paper.id).unwrap();

    let entry = engine
        .create_note(NewNote {
            date: Some(day(2026, 3, 5)),
            ..note_of("Seminar predat", &[&idea.id])
        })
        .unwrap();
    let categorized = |category| NotePatch {
        report_category: Some(category),
        ..Default::default()
    };
    engine
        .update_note(&entry.id, categorized(Some(ReportCategory::Teaching)))
        .unwrap();
    let trip = engine
        .add_trip("Conferință", Some(day(2026, 3, 20)), Some(day(2026, 3, 22)), None, "")
        .unwrap();
    engine
        .update_trip(
            &trip.id,
            TripPatch {
                report_category: Some(Some(ReportCategory::Conference)),
                ..Default::default()
            },
        )
        .unwrap();

    let all = engine.list_activities(day(2026, 3, 1), day(2026, 3, 31)).unwrap();
    let seen: Vec<(ActivityKind, &str, ReportCategory)> =
        all.iter().map(|a| (a.kind, a.title.as_str(), a.category)).collect();
    assert_eq!(
        seen,
        vec![
            (ActivityKind::Task, "Trimite articolul", ReportCategory::Publication),
            (ActivityKind::Note, "Seminar predat", ReportCategory::Teaching),
            (ActivityKind::Trip, "Conferință", ReportCategory::Conference),
        ]
    );
    assert!(all[0].category.is_scientific() && !all[1].category.is_scientific());
    // A narrower period keeps only what falls inside it; an archived trip drops out.
    assert_eq!(
        engine
            .list_activities(day(2026, 3, 10), day(2026, 3, 31))
            .unwrap()
            .len(),
        1
    );
    engine.archive_trip(&trip.id).unwrap();
    assert!(engine
        .list_activities(day(2026, 3, 10), day(2026, 3, 31))
        .unwrap()
        .is_empty());
    // Clearing a category removes the entry from the list.
    engine.update_note(&entry.id, categorized(None)).unwrap();
    assert_eq!(
        engine.list_activities(day(2026, 3, 1), day(2026, 3, 31)).unwrap().len(),
        1
    );
    assert!(engine.update_note("nope", categorized(None)).is_err());
}

#[test]
fn migration_0012_keeps_a_version_11_database_whole() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v11.db");
    {
        let mut conn = rusqlite::Connection::open(&path).unwrap();
        crate::db::configure(&conn).unwrap();
        crate::db::migrate_to(&mut conn, T0, 11).unwrap();
        conn.execute_batch(&format!(
            "INSERT INTO trip (id, title, source, verified, created_at, updated_at)
             VALUES ('t', 'Veche', 'user', 1, '{T0}', '{T0}');"
        ))
        .unwrap();
    }
    let engine = Engine::open_with_clock(Some(&path), TestClock::new(T1).clock()).unwrap();
    let trip = engine.get_trip("t").unwrap();
    assert_eq!((trip.title.as_str(), trip.report_category), ("Veche", None));
}

#[test]
fn a_trip_keeps_markdown_notes_and_a_version_12_database_opens() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v12.db");
    {
        let mut conn = rusqlite::Connection::open(&path).unwrap();
        crate::db::configure(&conn).unwrap();
        crate::db::migrate_to(&mut conn, T0, 12).unwrap();
        conn.execute_batch(&format!(
            "INSERT INTO trip (id, title, source, verified, created_at, updated_at)
             VALUES ('t', 'Veche', 'user', 1, '{T0}', '{T0}');"
        ))
        .unwrap();
    }
    let mut engine = Engine::open_with_clock(Some(&path), TestClock::new(T1).clock()).unwrap();
    assert_eq!(engine.get_trip("t").unwrap().notes, "");
    let trip = engine
        .update_trip(
            "t",
            TripPatch {
                notes: Some("## Transport\n- tren".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(trip.notes, "## Transport\n- tren");
}

#[test]
fn archiving_one_parent_keeps_an_idea_that_also_sits_under_another() {
    let mut engine = Engine::open_in_memory().unwrap();
    let a = engine.add_idea(None, "A", "").unwrap();
    let b = engine.add_idea(None, "B", "").unwrap();
    let shared = engine.add_idea(Some(&a.id), "Shared", "").unwrap();
    let below = engine.add_idea(Some(&shared.id), "Below", "").unwrap();
    let own = engine.add_idea(Some(&a.id), "Own", "").unwrap();
    engine.link_idea_parent(&shared.id, &b.id).unwrap();
    let open = |e: &Engine| -> Vec<String> {
        let mut titles: Vec<String> = e.list_ideas(false).unwrap().into_iter().map(|i| i.title).collect();
        titles.sort();
        titles
    };

    engine.archive_idea(&a.id).unwrap();
    assert_eq!(open(&engine), ["B", "Below", "General", "Shared"]);
    assert_eq!(engine.get_idea(&shared.id).unwrap().parent_id, Some(b.id.clone()));
    assert!(engine.get_idea(&own.id).unwrap().archived_at.is_some());
    assert!(engine.get_idea(&below.id).unwrap().archived_at.is_none());

    // Restoring shows it under both again.
    engine.unarchive_idea(&a.id).unwrap();
    assert_eq!(open(&engine).len(), 6);
    assert_eq!(engine.list_idea_links().unwrap(), [(shared.id.clone(), a.id.clone())]);

    // Deleting the archived parent for good does not take the shared idea either.
    engine.archive_idea(&a.id).unwrap();
    engine.delete_idea(&a.id).unwrap();
    assert_eq!(open(&engine), ["B", "Below", "General", "Shared"]);
}

#[test]
fn an_extra_parent_shows_and_moves_with_what_hangs_below_it() {
    let now = Arc::new(std::sync::Mutex::new("2026-11-01T09:00:00Z".to_string()));
    let clock = now.clone();
    let mut engine = Engine::open_with_clock(None, Arc::new(move || clock.lock().unwrap().clone())).unwrap();
    let a = engine.add_idea(None, "A", "").unwrap();
    let b = engine.add_idea(None, "B", "").unwrap();
    let shared = engine.add_idea(Some(&a.id), "Shared", "").unwrap();
    engine.link_idea_parent(&shared.id, &b.id).unwrap();
    engine.add_task("T", &[&shared.id], None, None).unwrap();
    *now.lock().unwrap() = "2026-11-10T09:00:00Z".to_string();
    engine.create_note(note_of("x", &[&shared.id])).unwrap();
    for parent in [&a, &b] {
        let filter = TaskFilter {
            idea_id: Some(parent.id.clone()),
            ..Default::default()
        };
        assert_eq!(engine.list_tasks(&filter).unwrap().len(), 1, "{}", parent.title);
        let notes = NoteFilter {
            idea_id: Some(parent.id.clone()),
            ..Default::default()
        };
        assert_eq!(engine.list_notes(&notes).unwrap().len(), 1);
        assert_eq!(
            engine.get_idea(&parent.id).unwrap().last_move_at,
            "2026-11-10T09:00:00Z"
        );
    }
}

#[test]
fn a_task_finished_after_midnight_counts_on_the_local_day() {
    let stamp = "2026-12-31T22:30:00Z";
    let mut engine = Engine::open_with_clock(None, Arc::new(move || stamp.to_string())).unwrap();
    let task = engine.add_task("T", &[], None, None).unwrap();
    let patch = TaskPatch {
        report_category: Some(Some(ReportCategory::Research)),
        ..Default::default()
    };
    engine.update_task(&task.id, patch).unwrap();
    engine.complete_task(&task.id).unwrap();
    // Whatever the time zone of the machine: SQL and the UI helper agree on the same local day.
    let local = local_date(stamp).unwrap();
    let list = engine.list_activities(local, local).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].date, local);
}

#[test]
fn a_task_is_deleted_only_from_the_archive() {
    let mut engine = Engine::open_in_memory().unwrap();
    let task = engine.add_task("T", &[], None, None).unwrap();
    assert!(engine.delete_task(&task.id).is_err());
    engine.archive_task(&task.id).unwrap();
    engine.delete_task(&task.id).unwrap();
}

#[test]
fn migration_0015_keeps_a_version_14_database_whole() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v14.db");
    {
        let mut conn = rusqlite::Connection::open(&path).unwrap();
        crate::db::configure(&conn).unwrap();
        crate::db::migrate_to(&mut conn, T0, 14).unwrap();
        conn.execute_batch(
            "INSERT INTO task (id, title, kind, due_date, priority, source, verified, created_at, updated_at)
             VALUES ('t', 'Vechi', 'code', '2026-05-01', 'high', 'user', 1, '2026-03-01T09:00:00Z', '2026-03-01T09:00:00Z');
             INSERT INTO task_idea (task_id, idea_id) VALUES ('t', '00000000-0000-7000-8000-000000000001');",
        )
        .unwrap();
    }
    let mut engine = Engine::open(&path).unwrap();
    let task = engine.get_task("t").unwrap();
    assert_eq!((task.title.as_str(), task.description.as_str()), ("Vechi", ""));
    assert_eq!(
        (task.due_date, task.priority),
        (Some(day(2026, 5, 1)), TaskPriority::High)
    );
    let patch = TaskPatch {
        description: Some(" Doar varianta scurtă. ".to_string()),
        ..Default::default()
    };
    assert_eq!(
        engine.update_task("t", patch).unwrap().description,
        "Doar varianta scurtă."
    );
    assert_eq!(engine.search("scurta").unwrap()[0].id, "t");
}

#[test]
fn a_search_among_some_kinds_finds_every_match_of_those() {
    let (mut engine, _) = engine();
    for n in 0..60 {
        engine.add_task(&format!("proba {n}"), &[], None, None).unwrap();
    }
    let note = engine.add_note("proba", "").unwrap();
    let hits = engine.search_only("proba", &[SearchKind::Note]).unwrap();
    assert_eq!(
        hits.iter().map(|h| h.id.as_str()).collect::<Vec<_>>(),
        [note.id.as_str()]
    );
    assert_eq!(engine.search_only("proba", &[SearchKind::Task]).unwrap().len(), 60);
}

#[test]
fn migration_0016_copies_articles_experiments_and_the_journal_into_notes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v15.db");
    {
        let mut conn = rusqlite::Connection::open(&path).unwrap();
        crate::db::configure(&conn).unwrap();
        crate::db::migrate_to(&mut conn, T0, 15).unwrap();
        conn.execute_batch(&format!(
            "INSERT INTO idea (id, title, last_move_at, created_at, updated_at) VALUES ('i', 'Tema', '{T0}', '{T0}', '{T0}');
             INSERT INTO article (id, title, authors, year, doi, problem, result, read_state, read_at, starred, verdict,
                                  code_available, code_link, limitations, source, created_at, updated_at, archived_at)
             VALUES ('a', 'Articol', 'Costa, Li', 2020, '10.1/x', 'P', 'R', 'read', '2026-02-03', 1, 'partial', 1,
                     'https://x.y', 'L', 'assistant', '{T0}', '{T1}', NULL),
                    ('b', 'Arhivat', '', NULL, NULL, '', '', 'to_read', NULL, 0, NULL, NULL, NULL, '', 'user', '{T0}',
                     '{T0}', '{T1}');
             INSERT INTO article_idea VALUES ('a', 'i');
             INSERT INTO experiment (id, title, date, state, metrics, created_at, updated_at)
             VALUES ('e', 'Exp', '2026-02-10', 'running', 'PSNR 30', '{T0}', '{T0}');
             INSERT INTO experiment_idea VALUES ('e', 'i');
             INSERT INTO journal_entry (id, idea_id, date, kind, text, report_category, created_at, updated_at)
             VALUES ('j', 'i', '2026-02-11', 'decision', 'Aleg A' || char(10) || 'pentru că merge', 'teaching', '{T0}', '{T0}'),
                    ('k', 'i', '2026-02-12', 'done', 'Scurt', NULL, '{T0}', '{T0}');
             INSERT INTO note (id, title, body, created_at, updated_at) VALUES ('n', 'Nota', 'x', '{T0}', '{T0}');
             INSERT INTO note_link VALUES ('n', 'article', 'a', 0), ('n', 'journal_entry', 'j', 0);
             INSERT INTO attachment (id, target_kind, target_id, kind, title, location, created_at, updated_at)
             VALUES ('t1', 'experiment', 'e', 'link', 'L', 'https://a.b', '{T0}', '{T0}'),
                    ('t2', 'journal_entry', 'j', 'link', 'L', 'https://a.b', '{T0}', '{T0}'),
                    ('t3', 'idea', 'i', 'link', 'L', 'https://a.b', '{T0}', '{T0}');"
        ))
        .unwrap();
    }
    let mut engine = Engine::open_with_clock(Some(&path), TestClock::new(T2).clock()).unwrap();
    // The database as it was is kept beside it.
    let copy = rusqlite::Connection::open(dir.path().join("backups/before-v16.db")).unwrap();
    let old: (i64, i64) = copy
        .query_row(
            "SELECT user_version, (SELECT count(*) FROM note) FROM pragma_user_version",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(old, (15, 1));
    let a = engine.get_note("a").unwrap();
    assert_eq!(
        (a.labels.as_slice(), a.source, a.date),
        (["articol".to_string()].as_slice(), Source::Assistant, day(2026, 3, 1))
    );
    assert_eq!(
        a.body,
        "Costa, Li, 2020\nDOI: 10.1/x\nCitit la 2026-02-03\nImportant\nMerită citit: parțial\nCod: https://x.y\n\n\
         ## Problemă\nP\n\n## Rezultat\nR\n\n## Limitări\nL"
    );
    assert_eq!(link_targets(&a), [(LinkKind::Idea, "i".to_string())]);
    assert_eq!(a.updated_at, T1);
    assert!(engine.get_note("b").unwrap().archived_at.is_some());
    let e = engine.get_note("e").unwrap();
    assert_eq!((e.labels[0].as_str(), e.date), ("experiment", day(2026, 2, 10)));
    assert_eq!(e.body, "Stare: în lucru\n\n## Metrici\nPSNR 30");
    let j = engine.get_note("j").unwrap();
    assert_eq!(
        (j.title.as_str(), j.body.as_str()),
        ("Aleg A", "Decizie: Aleg A\npentru că merge")
    );
    assert!(j.labels.is_empty());
    assert_eq!(j.report_category, Some(ReportCategory::Teaching));
    let k = engine.get_note("k").unwrap();
    assert_eq!((k.title.as_str(), k.body.as_str()), ("Scurt", ""));
    // The note that pointed at them still does, and every attachment has its owner.
    let n = engine.get_note("n").unwrap();
    assert_eq!(
        link_targets(&n),
        [(LinkKind::Note, "a".to_string()), (LinkKind::Note, "j".to_string())]
    );
    for (target, id) in [
        (AttachmentTarget::Note, "e"),
        (AttachmentTarget::Note, "j"),
        (AttachmentTarget::Idea, "i"),
    ] {
        assert_eq!(engine.list_attachments(target, id).unwrap().len(), 1, "{id}");
    }
    // Searchable at once, once each; the archived one is not.
    assert_eq!(engine.search("psnr").unwrap().len(), 1);
    assert!(engine.search("arhivat").unwrap().is_empty());
    // The old rows are still in the file, and opening it again copies nothing twice.
    assert_eq!(count(&engine, "SELECT count(*) FROM article"), 2);
    assert_eq!(count(&engine, "SELECT count(*) FROM journal_entry"), 2);
    drop(engine);
    engine = Engine::open(&path).unwrap();
    assert_eq!(count(&engine, "SELECT count(*) FROM note"), 6);
    assert_eq!(count(&engine, "SELECT count(*) FROM pragma_foreign_key_check"), 0);
}

#[test]
fn every_theme_gets_its_own_color_and_can_change_it() {
    let (mut engine, _) = engine();
    let first = engine.get_idea(DEFAULT_IDEA_ID).unwrap().color.unwrap();
    let theme = engine.add_idea(None, "Tema", "").unwrap();
    let sub = engine.add_idea(Some(&theme.id), "Sub", "").unwrap();
    assert!(theme.color.is_some_and(|c| c != first));
    assert_eq!(sub.color, None, "it carries the color of its theme");
    let patch = IdeaPatch {
        color: Some(IdeaColor::Teal),
        ..Default::default()
    };
    assert_eq!(
        engine.update_idea(&theme.id, patch).unwrap().color,
        Some(IdeaColor::Teal)
    );
    // The next themes take what is not used yet.
    let third = engine.add_idea(None, "Alta", "").unwrap();
    assert!(third.color.is_some_and(|c| c != first && c != IdeaColor::Teal));
}

#[test]
fn a_note_changes_day_and_lists_come_by_day() {
    let (mut engine, _) = engine();
    let first = engine.add_note("Prima", "").unwrap();
    engine.add_note("A doua", "").unwrap();
    assert_eq!(first.date, day(2026, 3, 1));
    let patch = NotePatch {
        date: Some(day(2026, 3, 9)),
        ..Default::default()
    };
    engine.update_note(&first.id, patch).unwrap();
    let titles: Vec<String> = engine
        .list_notes(&NoteFilter::default())
        .unwrap()
        .into_iter()
        .map(|n| n.title)
        .collect();
    assert_eq!(titles, ["Prima", "A doua"]);
}

#[test]
fn labels_are_the_users_own_words_and_the_same_word_is_one_label() {
    let (mut engine, _) = engine();
    let words = |w: &[&str]| w.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let labeled = |title: &str, labels: &[&str]| NewNote {
        labels: words(labels),
        ..note_of(title, &[])
    };
    let a = engine
        .create_note(labeled("A", &["  Rețetă  de iarnă ", "", "rețetă DE iarnă"]))
        .unwrap();
    assert_eq!(a.labels, ["Rețetă de iarnă"]);
    // Typed another way it is still the label already in use.
    let b = engine.create_note(labeled("B", &["ȘTIRI", "REȚETĂ de iarnă"])).unwrap();
    assert_eq!(b.labels, ["ȘTIRI", "Rețetă de iarnă"]);
    let list = |e: &Engine| -> Vec<(String, usize)> {
        e.note_labels()
            .unwrap()
            .into_iter()
            .map(|l| (l.name, l.notes))
            .collect()
    };
    let pairs = |w: &[(&str, usize)]| w.iter().map(|(n, c)| (n.to_string(), *c)).collect::<Vec<_>>();
    assert_eq!(list(&engine), pairs(&[("Rețetă de iarnă", 2), ("ȘTIRI", 1)]));
    let filter = NoteFilter {
        label: Some("știri".to_string()),
        ..Default::default()
    };
    assert_eq!(engine.list_notes(&filter).unwrap().len(), 1);
    assert_eq!(engine.search("stiri").unwrap().len(), 1, "labels are searched too");

    let patch = NotePatch {
        labels: Some(Vec::new()),
        ..Default::default()
    };
    assert!(engine.update_note(&b.id, patch.clone()).unwrap().labels.is_empty());
    assert!(engine.search("stiri").unwrap().is_empty());
    // Off every note it is still in the list.
    assert_eq!(list(&engine), pairs(&[("Rețetă de iarnă", 1), ("ȘTIRI", 0)]));
    assert!(engine.update_note("missing", patch).is_err());
    engine.archive_note(&a.id).unwrap();
    engine.delete_note(&a.id).unwrap();
    assert_eq!(list(&engine).len(), 2);
}

#[test]
fn the_list_of_labels_is_changed_on_every_note_at_once() {
    let (mut engine, _) = engine();
    let labeled = |title: &str| NewNote {
        labels: vec!["carte".to_string(), "acasă".to_string()],
        ..note_of(title, &[])
    };
    let a = engine.create_note(labeled("A")).unwrap().id;
    let b = engine.create_note(labeled("B")).unwrap().id;
    engine.archive_note(&b).unwrap();
    let rename = |from: &str, to: &str| LabelChange::Rename {
        from: from.to_string(),
        to: to.to_string(),
    };
    engine
        .change_labels(&[rename("carte", " Cărți "), LabelChange::Add("idee bună".to_string())])
        .unwrap();
    for id in [&a, &b] {
        assert_eq!(engine.get_note(id).unwrap().labels, ["Cărți", "acasă"]);
    }
    assert_eq!(engine.search("carti").unwrap().len(), 1, "the search follows");
    // Only the case.
    engine.change_labels(&[rename("Cărți", "cărți")]).unwrap();
    // One wrong change and none is made.
    let wrong = [LabelChange::Delete("acasă".to_string()), rename("cărți", "IDEE bună")];
    assert!(matches!(engine.change_labels(&wrong), Err(Error::LabelExists)));
    assert_eq!(engine.get_note(&a).unwrap().labels, ["cărți", "acasă"]);
    assert!(engine.change_labels(&[rename("cărți", " ")]).is_err());
    assert!(engine
        .change_labels(&[LabelChange::Delete("lipsă".to_string())])
        .is_err());

    engine
        .change_labels(&[LabelChange::Delete("cărți".to_string())])
        .unwrap();
    assert_eq!(engine.get_note(&a).unwrap().labels, ["acasă"]);
    assert_eq!(engine.get_note(&b).unwrap().labels, ["acasă"], "archived notes too");
    assert!(engine.search("carti").unwrap().is_empty());
}

#[test]
fn a_finished_next_step_moves_the_idea_and_those_above_it() {
    let clock = TestClock::new(T0);
    let mut engine = Engine::open_with_clock(None, clock.clock()).unwrap();
    let theme = engine.add_idea(None, "Tema", "").unwrap();
    let sub = engine.add_idea(Some(&theme.id), "Sub", "").unwrap();
    engine.set_next_step(&sub.id, "Scrie schița").unwrap();
    clock.set(T2);
    let after = engine.finish_next_step(&sub.id).unwrap();
    assert_eq!((after.next_step.as_str(), after.last_move_at.as_str()), ("", T2));
    assert_eq!(engine.get_idea(&theme.id).unwrap().last_move_at, T2);
    assert!(engine.search("schita").unwrap().is_empty());
    assert!(engine.finish_next_step("missing").is_err());
}

#[test]
fn a_database_from_under_the_old_name_stays_in_use() {
    let dir = tempfile::tempdir().unwrap();
    let make = |folder: &str| {
        std::fs::create_dir_all(dir.path().join(folder)).unwrap();
        std::fs::write(dir.path().join(folder).join("planner.db"), "").unwrap();
    };
    let new = dir.path().join("Life-Planner/planner.db");
    assert_eq!(crate::default_db_path(dir.path()), new);
    make("Academic-Planner-v2");
    assert!(crate::default_db_path(dir.path()).ends_with("Academic-Planner-v2/planner.db"));
    make("Life-Planner");
    assert_eq!(crate::default_db_path(dir.path()), new);
}
