<p align="center"><img src="assets/icons/icon-1024.png" width="96" alt=""></p>
<h1 align="center">Life Planner</h1>
<p align="center">Ideas, tasks, notes and trips, with the next step for each thing you care about.<br>Everything stays on your computer.</p>
<p align="center"><a href="../../releases/latest"><b>Download for macOS or Windows</b></a></p>

![Today: a card for each theme with its next step, and a few numbers](docs/images/today.png)

- **Yours.** Your data is one file on your disk. No account, no server, no tracking.
- **Little to learn.** Six screens, nothing to configure. English and Romanian, light and dark.
- **Open to any AI assistant.** An optional MCP server lets an assistant read the planner and add to it. It cannot delete anything.
- **Free and open source.** Written in Rust.

[Install](#install) · [Tutorial](#a-short-tutorial) · [Your data](#your-data) · [AI assistants](#use-it-with-an-ai-assistant-mcp) · [Contributing](#contributing) · [How it is made](#how-it-is-made)

## Install

Download the latest version from the [Releases](../../releases/latest) page. The app is not signed with a paid Apple or Microsoft certificate, so the first launch needs one more step.

**macOS (Apple Silicon)**

1. Open the `.dmg` file and drag **Life Planner** onto **Applications**.
2. Open it. If macOS says it cannot check the app, go to **System Settings › Privacy & Security** and choose **Open Anyway**. This is needed only once.

**Windows (x64)**

1. Unzip the `.zip` file in a folder where it can stay, such as `Documents\Life Planner`.
2. Run `planner.exe`. If SmartScreen appears, choose **More info › Run anyway**.

After that the app keeps itself up to date: once a day it looks for a new version, and when there is one, an **Update** button appears in the sidebar. One click downloads it, checks it, installs it and restarts the app. You can turn the daily check off in **Settings**.

## A short tutorial

Ten minutes, with a kitchen renovation as the example. Use something of your own instead.

### 1. Write down what you are working on

![Ideas: the tree on the left, the open idea on the right](docs/images/ideas.png)

1. Open **Ideas** and choose **New theme**. Type `Kitchen renovation` and press <kbd>Enter</kbd>.
2. Press the **+** on its row to add something under it, such as `Custom furniture`. There can be three levels.
3. Open an idea and write its **next step**: the smallest thing that moves it forward.

Each theme gets a color, and everything under it carries that color through the app. To choose another one, open the theme and press **⋯**. The same menu can pause an idea, attach files and links, or archive it.

### 2. Add tasks and notes where they belong

Inside an open idea there is one field with a **+**. Choose **Task** or **Note**, type, and press <kbd>Enter</kbd>. The cursor stays, so you can type the next one.

### 3. Go through your tasks

![Tasks by day, with one of them open](docs/images/tasks-by-day.png)

**By day** reads like a diary: what is late, each day of the week ahead, later, and someday. Click a task to open it, then change its words, day or priority right there. Click the circle when it is done.

You can also type a new task at the top. Choose the idea it belongs to on the right.

![Tasks by theme](docs/images/tasks-by-theme.png)

**By theme** shows the same tasks in one block for each theme.

### 4. Write notes, with labels of your own

![Notes: a note with a new label being typed](docs/images/notes.png)

- Press **Edit** to write. Notes use Markdown: `# Heading`, `- list`, `**bold**`, tables.
- Type `[[Balcony garden]]` to link to the idea or note with that title.
- Press **+ Label** and type any word. Your labels then filter the list at the top. **Edit the labels** renames or deletes one on every note at once.

### 5. Start each day on Today

**Today** has a card for each active theme, with its next step. When you have done the step, click the circle and the card asks *And now?* Type the step after it. A theme you have not touched for a month says for how long.

Below are a few numbers: what you finished and wrote in the last 7 days, what an assistant added, and the days until your next trip. Click a number to see what is behind it.

### 6. Plan a trip

![Trips: notes, dates and a list of things to prepare](docs/images/trips.png)

A trip has dates, a deadline, notes, costs, and a list of things to prepare. Costs are added up for each currency and never converted.

### Good to know

- **Search** on Today looks through ideas, notes and tasks. Accents and capitals do not matter.
- <kbd>Cmd</kbd>/<kbd>Ctrl</kbd> + <kbd>N</kbd> adds what the current screen is about.
- Things are **archived** first. Only the **Archive** screen can delete for good, and it asks before it does.
- **⋯** at the top of Notes, Tasks and Trips exports them to Excel.
- **Settings** has the language, the look, updates, and the folder with your data.

## Your data

Everything is in one file, `planner.db`:

| System | Folder |
| --- | --- |
| macOS | `~/Library/Application Support/Life-Planner/` |
| Windows | `%APPDATA%\Life-Planner\` |

If you used the app when it was called Academic Planner, your data stays in the `Academic-Planner-v2` folder and is used from there.

- **Daily backup.** Each day you start the app, a copy goes in the `backups` folder. The newest 7 are kept.
- **Backup before an upgrade.** When a new version changes the format of the file, the file as it was is first kept as `backups/before-v<number>.db`.
- **To restore**, close the app and any assistant that uses it, then put a backup in place of `planner.db`.
- **Attachments** are only references to files on your disk. The planner never copies, moves or changes them.
- **The network** is used for one thing: asking GitHub whether there is a new version. Nothing about you or your data is sent.

To use another file, start the app with `--db <file>` or set `PLANNER_DB`.

## Use it with an AI assistant (MCP)

`planner-mcp` is a server for the [Model Context Protocol](https://modelcontextprotocol.io), an open standard. It works with any assistant or editor that can start a local MCP server, whoever makes it. You can then ask "what is late this week?" or "save this as a note under Kitchen renovation".

The assistant works on the same file as the app, on your computer, and the open app shows its changes within a second. It has **no tools to delete or archive**, and what it adds is counted on Today. Remember that what your assistant reads is handled by the assistant you chose, under its own terms.

The server comes with the app. **Settings › AI assistant** shows its path and copies it:

| System | Path |
| --- | --- |
| macOS | `/Applications/Life Planner.app/Contents/MacOS/planner-mcp` |
| Windows | `planner-mcp.exe`, next to `planner.exe` |

Open the app once first, so that the database exists. Then add the server to your assistant. Most of them use a JSON file with this form:

```json
{
  "mcpServers": {
    "life-planner": {
      "command": "/Applications/Life Planner.app/Contents/MacOS/planner-mcp",
      "args": []
    }
  }
}
```

Some name things differently, so look for "MCP" or "local server" in the help of yours. It is a **stdio** server, with no address, port or key to fill in. A few start it with a command instead, for example:

```bash
claude mcp add life-planner -- "/Applications/Life Planner.app/Contents/MacOS/planner-mcp"
```

<details>
<summary>The tools it offers</summary>

| About | Tools |
| --- | --- |
| Overview | `today`, `search`, `list_activities` |
| Ideas | `list_ideas`, `get_idea`, `add_idea`, `update_idea`, `split_idea`, `set_idea_state`, `set_next_step`, `link_idea_parent` |
| Tasks | `list_tasks`, `add_task`, `update_task`, `complete_task`, `link_task` |
| Notes | `list_notes`, `get_note`, `add_note`, `update_note`, `link_note` |
| Trips | `list_trips`, `add_trip`, `update_trip_notes`, `add_trip_cost`, `add_trip_prep` |
| Files and links | `add_attachment` |

</details>

After the app updates itself, restart your assistant so that it starts the new server too.

## Contributing

Ideas, bug reports and changes are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) says how to build the app, what is checked, and what fits the project. To report a security problem, see [SECURITY.md](SECURITY.md).

To build it you need [Rust](https://rustup.rs) 1.95 or newer:

```bash
git clone https://github.com/AlexFar10/life-planner.git
cd life-planner
cargo run -p planner-app -- --db try.db
```

`--db try.db` keeps your real data out of it.

## How it is made

| Part | What is in it |
| --- | --- |
| [`crates/planner-core`](crates/planner-core) | The data model, the SQLite storage, the migrations and the `Engine`, the only way to read or change data |
| [`crates/planner-app`](crates/planner-app) | The desktop app, with [egui](https://github.com/emilk/egui) |
| [`crates/planner-mcp`](crates/planner-mcp) | The MCP server, on the same `Engine` |
| [`assets`](assets) | Fonts, icons and the texts in both languages |

Every change to the data is one transaction, and migrations only add: old tables stay in the file. The rules the code follows are in [CONTRIBUTING.md](CONTRIBUTING.md#rules-the-code-follows).

## License

[MIT](LICENSE)
