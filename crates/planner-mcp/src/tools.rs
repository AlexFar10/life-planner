//! The tools the assistant can call. Descriptions are in English: they are read by the model.

use chrono::{Local, NaiveDate};
use planner_core::{
    AttachmentKind, AttachmentTarget, Engine, IdeaColor, IdeaPatch, IdeaState, LinkKind, NewNote, NoteFilter,
    NotePatch, ReportCategory, TaskFilter, TaskPatch, TaskPriority, TripPatch,
};
use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::args::Args;

type Out = Result<Value, String>;

/// Turns an Engine failure into the short message the assistant sees.
trait Db<T> {
    fn db(self) -> Result<T, String>;
}

impl<T> Db<T> for planner_core::Result<T> {
    fn db(self) -> Result<T, String> {
        self.map_err(|e| e.to_string())
    }
}

fn val<T: Serialize>(value: &T) -> Out {
    serde_json::to_value(value).map_err(|e| e.to_string())
}

// ------------------------------------------------------------------------------------------ definitions

fn s(description: &str) -> Value {
    json!({"type": "string", "description": description})
}
fn date(description: &str) -> Value {
    json!({"type": "string", "description": format!("{description} (YYYY-MM-DD)"), "pattern": r"^\d{4}-\d{2}-\d{2}$"})
}
fn flag(description: &str) -> Value {
    json!({"type": "boolean", "description": description})
}
fn strings(description: &str) -> Value {
    json!({"type": "array", "items": {"type": "string"}, "description": description})
}
fn one_of(description: &str, values: &[&str]) -> Value {
    json!({"type": "string", "enum": values, "description": description})
}

fn tool(name: &str, description: &str, props: Vec<(&str, Value)>, required: &[&str]) -> Value {
    let properties: Map<String, Value> = props.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
    json!({
        "name": name,
        "description": description,
        "inputSchema": {"type": "object", "properties": properties, "required": required},
    })
}

const TASK_PRIORITIES: [&str; 3] = ["high", "medium", "low"];
const REPORT_CATEGORIES: [&str; 10] = [
    "publication",
    "conference",
    "summer_school",
    "research",
    "teaching",
    "supervision",
    "committees",
    "organizing",
    "outreach",
    "mobility",
];
const COLORS: [&str; 8] = ["yellow", "coral", "blue", "violet", "teal", "pink", "green", "gray"];
const STATES: [&str; 4] = ["active", "paused", "done", "rejected"];
const ATTACH_TARGETS: [&str; 2] = ["idea", "note"];
const ATTACH_KINDS: [&str; 2] = ["file", "link"];
const LINK_KINDS: [&str; 3] = ["idea", "task", "note"];

pub fn tool_definitions() -> Vec<Value> {
    vec![
        tool(
            "today",
            "Overview for a day: deadlines (tasks and trips) over the next week and anything overdue, active ideas \
             with the longest quiet first. Start here.",
            vec![("today", date("The day to compute for; defaults to the system date"))],
            &[],
        ),
        tool(
            "list_ideas",
            "All ideas as a flat list (parents before children; at most three levels: theme, subtheme, topic).",
            vec![("include_archived", flag("Also list archived ideas"))],
            &[],
        ),
        tool(
            "get_idea",
            "One idea with its tasks, notes and attachments; those of its sub-ideas too.",
            vec![("id", s("Idea id"))],
            &["id"],
        ),
        tool(
            "add_idea",
            "Add an idea under a parent (omit parent_id for a new theme).",
            vec![
                ("title", s("Idea title")),
                ("parent_id", s("Parent idea id; omit for a top-level theme")),
                ("description", s("Longer description")),
            ],
            &["title"],
        ),
        tool(
            "update_idea",
            "Change an idea's title or description, or the label color of a theme.",
            vec![
                ("id", s("Idea id")),
                ("title", s("New title")),
                ("description", s("New description")),
                ("color", one_of("Label color of a theme", &COLORS)),
            ],
            &["id"],
        ),
        tool(
            "split_idea",
            "Split a theme or subtheme into two or more sub-ideas (as many as needed, in order). A topic cannot be split.",
            vec![("id", s("Idea id")), ("titles", strings("Two or more titles"))],
            &["id", "titles"],
        ),
        tool(
            "set_idea_state",
            "Set an idea's state.",
            vec![("id", s("Idea id")), ("state", one_of("New state", &STATES))],
            &["id", "state"],
        ),
        tool(
            "set_next_step",
            "Set the idea's next step (empty text clears it).",
            vec![("id", s("Idea id")), ("next_step", s("The next step"))],
            &["id", "next_step"],
        ),
        tool(
            "add_attachment",
            "Attach a link (web address) or a file (its path on the user's disk, which is only referred to, never read, copied or changed) to an idea or a note.",
            vec![
                ("target", one_of("What it is attached to", &ATTACH_TARGETS)),
                ("target_id", s("Id of the idea or note")),
                ("kind", one_of("file or link", &ATTACH_KINDS)),
                ("location", s("Path of the file, or a web address starting with http:// or https://")),
                ("title", s("Short name; defaults to the file name or the site")),
            ],
            &["target", "target_id", "kind", "location"],
        ),
        tool(
            "list_tasks",
            "List tasks, newest filters first. All given filters must hold.",
            vec![
                ("idea_id", s("Only tasks of this idea or its sub-ideas")),
                ("done", flag("true: only done; false: only open")),
                ("overdue", flag("true: only open tasks past their due date")),
                ("today", date("Day used for 'overdue'; defaults to the system date")),
            ],
            &[],
        ),
        tool(
            "add_task",
            "Add a task linked to at least one idea.",
            vec![
                ("title", s("Task title")),
                ("description", s("A few words on what it is about, shown when the task is opened")),
                ("idea_ids", strings("One or more idea ids")),
                ("due_date", date("Due day")),
                ("code_link", s("Web address of the code, if any")),
                ("priority", one_of("How much it matters (default medium)", &TASK_PRIORITIES)),
                ("report_category", one_of("Category in the yearly activity report; null clears it", &REPORT_CATEGORIES)),
            ],
            &["title", "idea_ids"],
        ),
        tool(
            "update_task",
            "Change a task. Send null or an empty string for due_date or code_link to clear it.",
            vec![
                ("id", s("Task id")),
                ("title", s("New title")),
                ("description", s("New short description; an empty string clears it")),
                ("priority", one_of("New priority", &TASK_PRIORITIES)),
                ("due_date", date("New due day, or null to clear")),
                ("code_link", s("New code link, or null to clear")),
                ("report_category", one_of("Category in the yearly activity report; null clears it", &REPORT_CATEGORIES)),
            ],
            &["id"],
        ),
        tool(
            "complete_task",
            "Mark a task done (it can be reopened by the user).",
            vec![("id", s("Task id"))],
            &["id"],
        ),
        tool(
            "link_task",
            "Link an additional idea to a task.",
            vec![("task_id", s("Task id")), ("idea_id", s("Idea id"))],
            &["task_id", "idea_id"],
        ),
        tool(
            "link_idea_parent",
            "Put an idea under one more parent, so it shows under both (same children). Refused when it would make a loop or a fourth level.",
            vec![("idea_id", s("The idea")), ("parent_id", s("The extra parent"))],
            &["idea_id", "parent_id"],
        ),
        tool(
            "search",
            "Full-text search over ideas, notes and tasks.",
            vec![("query", s("What to look for"))],
            &["query"],
        ),
        tool(
            "list_notes",
            "List notes, the latest day first, each with its labels (the user's own words). All given filters must hold.",
            vec![
                ("label", s("Only notes with this label")),
                ("idea_id", s("Only notes of this idea or its sub-ideas")),
                ("linked_kind", one_of("Kind of the item the notes link to", &LINK_KINDS)),
                ("linked_id", s("Id of that item")),
            ],
            &[],
        ),
        tool(
            "add_note",
            "Add a note under one or more ideas. Keep it short and look for an existing one first. The body is \
             Markdown; [[Title]] links to the idea or note with that title. Write only what you actually know.",
            vec![
                ("title", s("Note title")),
                ("body", s("Text, Markdown")),
                ("labels", strings("Labels, in the user's words; none is fine. Use ones already in use (see list_notes) before making a new one")),
                ("idea_ids", strings("Ideas it belongs to")),
                ("date", date("The day it is about; defaults to today")),
                ("report_category", one_of("Category in the yearly activity report", &REPORT_CATEGORIES)),
            ],
            &["title"],
        ),
        tool(
            "update_note",
            "Change a note (only what is given); [[Title]] links are re-read from the new text.",
            vec![
                ("id", s("Note id")),
                ("title", s("New title")),
                ("body", s("New text, whole")),
                ("labels", strings("The whole new list of labels; an empty list takes them all off")),
                ("date", date("New day")),
                ("report_category", one_of("Category in the yearly activity report; null clears it", &REPORT_CATEGORIES)),
            ],
            &["id"],
        ),
        tool(
            "link_note",
            "Link a note to an idea, a task or another note.",
            vec![
                ("note_id", s("Note id")),
                ("kind", one_of("Kind of the target", &LINK_KINDS)),
                ("target_id", s("Target id")),
            ],
            &["note_id", "kind", "target_id"],
        ),
        tool(
            "get_note",
            "One note with its text and links.",
            vec![("id", s("Note id"))],
            &["id"],
        ),
        tool(
            "list_trips",
            "All trips with their costs, totals per currency and preparation list.",
            vec![],
            &[],
        ),
        tool(
            "add_trip",
            "Add a trip.",
            vec![
                ("title", s("Trip title")),
                ("start_date", date("First day")),
                ("end_date", date("Last day")),
                ("deadline_date", date("A deadline for it, e.g. registration")),
                ("deadline_label", s("What the deadline is")),
                ("report_category", one_of("Category in the yearly activity report; null clears it", &REPORT_CATEGORIES)),
            ],
            &["title"],
        ),
        tool(
            "list_activities",
            "What was done in a period and carries a report category: finished tasks, notes and trips, \
             oldest first, for the activity report.",
            vec![
                ("from", date("First day of the period")),
                ("to", date("Last day of the period")),
            ],
            &["from", "to"],
        ),
        tool(
            "update_trip_notes",
            "Replace the notes of a trip (Markdown). Use these headings in this order when they apply: \
             '## Acte și intrare', '## Transport', '## Cazare', '## Bani', '## Urgențe'. Send the whole text; \
             an empty string clears it.",
            vec![("trip_id", s("Trip id")), ("notes", s("The notes, as Markdown"))],
            &["trip_id", "notes"],
        ),
        tool(
            "add_trip_cost",
            "Add a cost to a trip. Totals are kept per currency and never converted.",
            vec![
                ("trip_id", s("Trip id")),
                ("label", s("What it is for")),
                ("amount", s("Amount as text with at most two decimals, e.g. \"123.45\"")),
                ("currency", s("Currency code, e.g. EUR or RON")),
            ],
            &["trip_id", "label", "amount", "currency"],
        ),
        tool(
            "add_trip_prep",
            "Add an item to a trip's preparation checklist.",
            vec![("trip_id", s("Trip id")), ("label", s("What to prepare"))],
            &["trip_id", "label"],
        ),
    ]
}

// ------------------------------------------------------------------------------------------------ calls

fn system_today() -> NaiveDate {
    Local::now().date_naive()
}

pub fn call(e: &mut Engine, name: &str, args: &Map<String, Value>) -> Out {
    let a = Args(args);
    match name {
        "today" => {
            let today = a.opt_date("today")?.unwrap_or_else(system_today);
            Ok(json!({
                "today": today.to_string(),
                "overview": val(&e.today_overview(today).db()?)?,
                "upcoming_deadlines_14_days": val(&e.upcoming_deadlines(today, 14).db()?)?,
            }))
        }
        "list_ideas" => val(&e.list_ideas(a.opt_bool("include_archived")?.unwrap_or(false)).db()?),
        "get_idea" => {
            let id = a.str("id")?;
            let idea = e.get_idea(&id).db()?;
            Ok(json!({
                "idea": val(&idea)?,
                "attachments": val(&e.list_attachments(AttachmentTarget::Idea, &id).db()?)?,
                "tasks": val(&e.list_tasks(&TaskFilter { idea_id: Some(id.clone()), ..Default::default() }).db()?)?,
                "notes": val(&e.list_notes(&NoteFilter { idea_id: Some(id), ..Default::default() }).db()?)?,
            }))
        }
        "add_idea" => {
            let parent = a.opt_str("parent_id")?;
            val(&e
                .add_idea(
                    parent.as_deref(),
                    &a.str("title")?,
                    &a.opt_str("description")?.unwrap_or_default(),
                )
                .db()?)
        }
        "update_idea" => val(&e
            .update_idea(
                &a.str("id")?,
                IdeaPatch {
                    title: a.opt_str("title")?,
                    description: a.opt_str("description")?,
                    color: a.opt_enum("color", IdeaColor::parse)?,
                },
            )
            .db()?),
        "split_idea" => {
            let titles = a.list("titles")?;
            if titles.len() < 2 {
                return Err("argument 'titles' must hold at least two titles".to_string());
            }
            val(&e.split_idea(&a.str("id")?, &titles).db()?)
        }
        "set_idea_state" => val(&e.set_state(&a.str("id")?, a.enum_("state", IdeaState::parse)?).db()?),
        "set_next_step" => val(&e.set_next_step(&a.str("id")?, &a.str("next_step")?).db()?),
        "add_attachment" => val(&e
            .add_attachment(
                a.enum_("target", AttachmentTarget::parse)?,
                &a.str("target_id")?,
                a.enum_("kind", AttachmentKind::parse)?,
                &a.opt_str("title")?.unwrap_or_default(),
                &a.str("location")?,
            )
            .db()?),
        "list_tasks" => {
            let overdue = a.opt_bool("overdue")?.unwrap_or(false);
            let mut filter = TaskFilter {
                idea_id: a.opt_str("idea_id")?,
                done: a.opt_bool("done")?,
                ..Default::default()
            };
            if overdue {
                filter.overdue_on = Some(a.opt_date("today")?.unwrap_or_else(system_today));
                filter.done = Some(false);
            }
            val(&e.list_tasks(&filter).db()?)
        }
        "add_task" => {
            let ideas = a.list("idea_ids")?;
            let refs: Vec<&str> = ideas.iter().map(String::as_str).collect();
            let link = a.opt_str("code_link")?;
            let description = a.opt_str("description")?;
            let priority = a.opt_enum("priority", TaskPriority::parse)?;
            let category = a.opt_enum("report_category", ReportCategory::parse)?;
            let task = e
                .add_task(&a.str("title")?, &refs, a.opt_date("due_date")?, link.as_deref())
                .db()?;
            if priority.is_some_and(|p| p != TaskPriority::Medium) || category.is_some() || description.is_some() {
                val(&e
                    .update_task(
                        &task.id,
                        TaskPatch {
                            description,
                            priority: priority.filter(|p| *p != TaskPriority::Medium),
                            report_category: category.map(Some),
                            ..Default::default()
                        },
                    )
                    .db()?)
            } else {
                val(&task)
            }
        }
        "update_task" => val(&e
            .update_task(
                &a.str("id")?,
                TaskPatch {
                    title: a.opt_str("title")?,
                    description: a.opt_str("description")?,
                    priority: a.opt_enum("priority", TaskPriority::parse)?,
                    due_date: a.nullable_date("due_date")?,
                    code_link: a.nullable_str("code_link")?,
                    report_category: a.nullable_enum("report_category", ReportCategory::parse)?,
                },
            )
            .db()?),
        "complete_task" => val(&e.complete_task(&a.str("id")?).db()?),
        "link_task" => val(&e.link_task(&a.str("task_id")?, &a.str("idea_id")?).db()?),
        "link_idea_parent" => {
            e.link_idea_parent(&a.str("idea_id")?, &a.str("parent_id")?).db()?;
            Ok(json!({ "linked": true }))
        }
        "search" => val(&e.search(&a.str("query")?).db()?),
        "list_notes" => {
            let linked_to = match (a.opt_enum("linked_kind", LinkKind::parse)?, a.opt_str("linked_id")?) {
                (Some(kind), Some(id)) => Some((kind, id)),
                (None, None) => None,
                _ => return Err("give both linked_kind and linked_id, or neither".to_string()),
            };
            val(&e
                .list_notes(&NoteFilter {
                    linked_to,
                    idea_id: a.opt_str("idea_id")?,
                    label: a.opt_str("label")?,
                    include_archived: false,
                })
                .db()?)
        }
        "get_note" => val(&e.get_note(&a.str("id")?).db()?),
        "add_note" => {
            let category = a.opt_enum("report_category", ReportCategory::parse)?;
            let note = e
                .create_note(NewNote {
                    labels: a.list("labels")?,
                    title: a.str("title")?,
                    body: a.opt_str("body")?.unwrap_or_default(),
                    date: a.opt_date("date")?,
                    idea_ids: a.list("idea_ids")?,
                })
                .db()?;
            match category {
                Some(category) => val(&e
                    .update_note(
                        &note.id,
                        NotePatch {
                            report_category: Some(Some(category)),
                            ..Default::default()
                        },
                    )
                    .db()?),
                None => val(&note),
            }
        }
        "update_note" => val(&e
            .update_note(
                &a.str("id")?,
                NotePatch {
                    title: a.opt_str("title")?,
                    body: a.opt_str("body")?,
                    labels: a.opt_list("labels")?,
                    date: a.opt_date("date")?,
                    report_category: a.nullable_enum("report_category", ReportCategory::parse)?,
                },
            )
            .db()?),
        "link_note" => val(&e
            .link_note(
                &a.str("note_id")?,
                a.enum_("kind", LinkKind::parse)?,
                &a.str("target_id")?,
            )
            .db()?),
        "list_trips" => {
            let mut out = Vec::new();
            for trip in e.list_trips().db()? {
                let mut v = val(&trip)?;
                v["totals"] = val(&e.trip_totals(&trip.id).db()?)?;
                out.push(v);
            }
            Ok(Value::Array(out))
        }
        "add_trip" => {
            let category = a.opt_enum("report_category", ReportCategory::parse)?;
            let trip = e
                .add_trip(
                    &a.str("title")?,
                    a.opt_date("start_date")?,
                    a.opt_date("end_date")?,
                    a.opt_date("deadline_date")?,
                    &a.opt_str("deadline_label")?.unwrap_or_default(),
                )
                .db()?;
            match category {
                Some(category) => val(&e
                    .update_trip(
                        &trip.id,
                        TripPatch {
                            report_category: Some(Some(category)),
                            ..Default::default()
                        },
                    )
                    .db()?),
                None => val(&trip),
            }
        }
        "list_activities" => val(&e
            .list_activities(
                a.opt_date("from")?.ok_or("missing required argument 'from'")?,
                a.opt_date("to")?.ok_or("missing required argument 'to'")?,
            )
            .db()?),
        "update_trip_notes" => val(&e
            .update_trip(
                &a.str("trip_id")?,
                TripPatch {
                    notes: Some(a.str("notes")?),
                    ..Default::default()
                },
            )
            .db()?),
        "add_trip_cost" => val(&e
            .add_trip_cost(
                &a.str("trip_id")?,
                &a.str("label")?,
                a.amount("amount")?,
                &a.str("currency")?.trim().to_uppercase(),
            )
            .db()?),
        "add_trip_prep" => val(&e.add_trip_prep(&a.str("trip_id")?, &a.str("label")?).db()?),
        other => Err(format!("unknown tool: {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_has_a_unique_name_and_an_object_schema() {
        let defs = tool_definitions();
        let mut names: Vec<&str> = defs.iter().map(|d| d["name"].as_str().unwrap()).collect();
        let count = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), count, "duplicate tool names");
        for d in &defs {
            assert_eq!(d["inputSchema"]["type"], "object");
            assert!(!d["description"].as_str().unwrap().is_empty());
            let props = d["inputSchema"]["properties"].as_object().unwrap();
            for r in d["inputSchema"]["required"].as_array().unwrap() {
                assert!(
                    props.contains_key(r.as_str().unwrap()),
                    "{} requires an unknown property",
                    d["name"]
                );
            }
        }
    }

    #[test]
    fn nothing_that_verifies_or_destroys_is_offered() {
        for d in tool_definitions() {
            let name = d["name"].as_str().unwrap();
            for banned in [
                "confirm",
                "verify",
                "delete",
                "remove",
                "archive",
                "unarchive",
                "reopen",
            ] {
                assert!(!name.contains(banned), "{name} must not be exposed");
            }
        }
    }

    #[test]
    fn every_defined_tool_is_handled() {
        let mut e = Engine::open_in_memory().unwrap();
        for d in tool_definitions() {
            let name = d["name"].as_str().unwrap();
            // Missing arguments give an error message, never "unknown tool".
            if let Err(message) = call(&mut e, name, &Map::new()) {
                assert!(
                    !message.starts_with("unknown tool"),
                    "{name} is defined but not handled"
                );
            }
        }
    }
}
