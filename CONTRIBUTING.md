# Contributing

Thank you for helping. This is a small project with a clear idea: **a calm planner for one person, on their own computer, with little to learn.** A change fits when it makes that simpler or more reliable.

## Before you start

- **A bug:** open an issue with what you did, what you expected and what happened. Do not attach your `planner.db`: it holds everything you wrote.
- **A new feature:** open an issue first, so we can agree on it before you spend time. Some things will not be added: accounts, sync through a server, tracking, and fields or types that users define.
- **A small fix or a translation:** go straight to a pull request.

## Build and run

You need [Rust](https://rustup.rs) 1.95 or newer.

```bash
cargo run -p planner-app -- --db try.db    # the app, on a file of its own
cargo run -p planner-mcp -- --db try.db    # the MCP server, on the same file
```

Always use `--db`. Without it the app opens your real planner.

## Send a change

1. Fork the repository and make a branch.
2. Make one change per pull request. Add a test for what it does.
3. Run what GitHub will run:

   ```bash
   cargo fmt
   cargo clippy --all-targets -- -D warnings
   cargo test --workspace
   ```

4. Open the pull request and say what changes for the person using the app. If it changes a screen, add a picture.

`main` is protected: changes get there through a pull request, after the checks pass and the maintainer has looked at them.

## Rules the code follows

- The interface never contains SQL. Reading and changing data goes through the `Engine` in `planner-core`.
- User data is never lost: migrations only add, and each one is tested on a database from the version before.
- Every text the user sees is in both `assets/locales/ro.json` and `en.json`. If you do not speak one of them, say so and we will help.
- Colors and sizes are only in `theme/tokens.rs`, and text has enough contrast in light and dark. The color of a theme says only which idea a thing belongs to.
- Everything can be reached from the keyboard and has a name for screen readers. A button with only an icon has a tooltip.
- Screens read the database when they open or after a change, never while drawing.
- As little text as possible on screen, and nothing shown twice.
- The MCP server never gets a tool that deletes or archives.
- The app goes online only to look for updates.

The tests also draw every screen into `screenshots/`, which helps when you review your own change. To redraw the pictures in the README:

```bash
cargo test -p planner-app readme_pictures -- --ignored
```

By contributing you agree that your work is published under the [MIT license](LICENSE).
