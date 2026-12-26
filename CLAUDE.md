# CLAUDE.md

Life Planner (called Academic Planner before): a simple, local-first planner for one person: ideas, tasks, notes, trips. Made for research, but nothing in it is tied to research. No server, no account; the network is used only to look for updates. Native Rust, SQLite, egui. macOS first, Windows later.

The model is **fixed** (no user-defined types or fields):

- **Ideas** form a tree of at most 3 levels (theme, subtheme, topic), any number of children per level, and an idea can sit under more than one parent (`idea_extra_parent`; no loops; the longest chain still fits 3 levels). State: active, paused, done or rejected; plus a next step and a `last_move_at`. A starting idea "General" exists at first (tasks without an idea go under it); it can be archived like any other, and then a new task must name an idea.
- Hanging off ideas: **tasks** (at least one idea each; a short description, a day, a priority; no types: the old `task.kind` column is written as `admin` and not read) and **notes**. A note is a title, a Markdown text, a day, zero or more ideas, `[[title]]` links and zero or more **labels**: the user's own words, no color, no templates. The list of labels (`label`) stands on its own: a label no note carries stays until the user deletes it, and it is renamed or deleted on every note at once (`Engine::change_labels`, from "Modifică etichetele"). The same word in another case is the same label.
- A theme has a **label color** (`IdeaColor`, given automatically, changed from its "⋯"); everything below it carries it (`Catalog::color`).
- **Attachments** (files by full local path, or web links) on ideas and notes.
- **Trips** (dates, a deadline, costs per currency in minor units, a preparation checklist), plus full-text **search** and the "today" view queries.
- Every idea, task, note, trip, trip cost and trip preparation item carries `source` (`user` or `assistant`). There is no confirmation step: the user checks what the assistant did by talking to it in the chat. The old `verified` columns stay in the schema (no data is dropped); nothing reads or writes them.

## Layout

- `crates/planner-core`: no GUI. SQLite storage, migrations (`PRAGMA user_version`), and the `Engine`. All business logic and all SQL live here. Every mutation is one transaction. Timestamps are stored in UTC; the day they fall on is read with `local_date`. The Engine never reads the clock for decisions: "today" is passed in; timestamps come from an injectable clock.
- `crates/planner-app`: egui UI only. `theme/tokens.rs` is the only place for colors, radii, spacing and type sizes. `app.rs` is the shell (dialogs, toasts, one reload of all caches after any change, and a poll of `Engine::data_version` about once a second for changes made by other programs); one `*_view.rs` per screen (`today_view`, `ideas_view`, `notes_view`, `tasks_view`, `trips_view`, `archive_view`); `markdown.rs` reads the Markdown subset of note previews; text that does not fit is cut with an ellipsis (`widgets::fit_text`/`cell_text`/`paint_pill_fit`) and shown in full in a tooltip, never wrapped into a neighbour; `actions.rs` lists what views can ask for; `catalog.rs` the shared idea breadcrumbs; `buf.rs` edit buffers that keep unsaved typing across reloads; each view's `pending()` lists what is typed but not saved, and `PlannerApp::save_typing` applies it before the screen or the open item changes and on quitting (a new edit field must be added to `pending()`); `dates.rs` the relative dates; `settings_view.rs` the settings page; `update.rs` updates, the only code that goes online (daily check, download, SHA-256, swap by renaming); `sample.rs` the sample data of the tests and of the README pictures (everyday subjects, in Romanian and English; nothing personal).
- `assets/locales/ro.json` and `en.json`: every UI string, by key. Romanian is the reference and the fallback; a test checks that English has exactly the same keys and placeholders. The settings page switches language and light/dark; `settings.rs` keeps the choices in `settings.json` next to the database. A first run takes the language of the system. `assets/fonts`, `assets/icons`.
- `crates/planner-mcp`: the MCP server (JSON-RPC over stdio, tools only). It opens the same database with `Source::Assistant`. It must never offer delete or archive tools (nor any confirm tool) (a test checks the names); `tools.rs` holds the tools, `args.rs` argument reading, `tests/stdio.rs` runs the real binary over pipes.
- `tools/make_icons.sh` rebuilds the icon files from `assets/icons/source/icon.svg`.

## Commands

```bash
cargo run -p planner-app                    # run (binary: planner); data in the Life-Planner folder (or in Academic-Planner-v2, from before)
cargo run -p planner-app -- --db /tmp/x.db  # a specific database (also: PLANNER_DB)
cargo run -p planner-mcp -- --db /path/planner.db   # MCP server on stdin/stdout (needs an existing database)
cargo test --workspace                      # unit, MCP and headless UI tests; also writes screenshots to target/ui-snapshots/ and screenshots/
cargo clippy --all-targets -- -D warnings   # must pass
cargo fmt --check                           # must pass
```

Rust 1.95+. `PLANNER_THEME=light|dark` forces a theme. When trying things out always pass `--db`, never the real data. `cargo test -p planner-app readme_pictures -- --ignored` redraws `docs/images` for the README. A push to main with a new `version` in `Cargo.toml` publishes a release (`.github/workflows/release.yml`). The snapshot test needs a GPU adapter and is skipped on Windows.

## Rules

1. The UI never builds SQL. Add an `Engine` method in `planner-core` with a test instead.
2. No hard-coded colors, radii, spacing or font sizes outside `theme/tokens.rs`. A new text/background pair goes into `Palette::text_pairs()` so the WCAG AA test (4.5:1) covers it in light and dark.
3. No user-visible string outside `assets/locales/ro.json` and `en.json`; use `tr("key")` / `trf("key", ..)`. A test checks that every key used exists and none is unused.
4. Icons are drawn with the painter (`icons.rs`), never font glyphs. Every icon-only button has a tooltip, which is also its accessible name.
5. Every interactive widget is keyboard reachable, shows the focus ring (`widgets::focus_ring`) and has an accessible label.
6. No per-frame database queries: load on navigation or after a change (or when `data_version` says another program wrote), then cache. Views report `Action`s; the app applies them with one Engine call each.
7. Local-first: nothing goes online except `update.rs`, which sends nothing about the user or their data. The tests never go online.
8. User data is never lost: migrations are additive and tested against a database seeded at the previous version; archiving and deleting each ask first ("are you sure?"); a dated backup is made at start (newest 7 kept), and before a migration the file as it was is kept as `backups/before-v<N>.db` (`db::copy_before_upgrade`). Ideas, tasks, notes and trips are archived first and can be deleted for good only from the Arhivate tab (`Engine::delete_*` refuses anything not archived). Articles, experiments and journal entries became notes in migration 0016 (`convert.rs`); their old tables stay in the file, unread. Archiving an idea keeps a child that also sits under another open parent. The MCP server has no archive, restore or delete tools.
9. Anything shown to the user is in Romanian or English (user's choice, Romanian by default). Code, comments, identifiers and tests are in English.
10. Keep it simple: this is a fixed-model planner, not a framework.
11. One look: the color of a theme says which idea a thing belongs to (dot, circle, name, head of the page) and nothing else; clay text is only what is late or missing; the selected choice is inverted; types and states are quiet text. Things are added where they belong: "+" on every row of the idea tree and inside the open idea, a button on Note and Deplasări, the field at the top of Task-uri, and Cmd+N. What is needed less often sits behind "⋯". Task-uri has two views of the same tasks, by day (a diary with hairlines, no cards) and by theme (one block on the ground of each theme), both with one-line rows (`task_line`) that say only what the heading does not; every other screen uses `task_row`. An open task is changed on its card, with no edit mode and no form. Azi is an overview and repeats no list from another screen: one card per active theme with its next step (its own, or that of the idea below it that moved last), a circle that finishes the step and asks for the next one, then a row of numbers for the last 7 days and the next trip. As little text as possible, no charts; a part with nothing to say is not drawn. Inside an idea one adds only a task or a note.
