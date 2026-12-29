# AGENTS.md

Guidance for AI coding agents (and people) working on cv-gen.

## What this project is

A static website where people fill in a form, watch their CV update live, and
take it away as a PDF, a JSON file, a share link or a zip of Typst sources.
There is no server: Typst runs in the browser as wasm.

- `docs/design.md`: architecture, decisions and their reasons. Read it first.
- `docs/backlog.md`: what to do next, in order.

Current state: design and tooling only. The app is not built yet, and
`src/main.rs` is the `cargo new` placeholder.

## Rules that must hold

1. **CV data stays in the browser.** No analytics, no third-party requests, and
   never put CV data in a URL path or query string. Share links use the
   fragment (`#`), which browsers do not send to the server.
2. **One pipeline.** The preview, the PDF and the zip all come from the same
   generated Typst files. Never add a second renderer for the preview.
3. **User text is data, not code.** Everything typed into the form is escaped
   before it reaches Typst. Share links and JSON files are untrusted input.
4. **Old files keep opening.** Any change to the JSON schema after the first
   release needs a version bump, a migration and a fixture of the old version.
5. **No real CVs in the repo.** Fixtures use the fictional Sam Taylor. Don't
   copy anything from the owner's own CV in `~/Documents/cv`, except from
   `cv-template/`, which is meant for sharing.

## Commands

[mise](https://mise.jdx.dev) manages the tools and tasks (see `mise.toml`):

```sh
mise install       # install the pinned tools
mise run setup     # install the git hooks, once per clone
mise run fmt       # format Rust and TOML
mise run lint      # clippy, warnings are errors
mise run lint:wasm # clippy for the browser target
mise run test      # all tests
mise run check     # every git hook on all files
```

Hooks are defined in `prek.toml` and run by
[prek](https://prek.j178.dev). Formatting, spelling and clippy run on commit,
tests on push. Don't bypass them with `--no-verify`; fix what they report.

CI (`.github/workflows/ci.yml`) runs `mise run check` and `mise run lint:wasm`.
Add new checks as mise tasks or hooks, so they run the same way locally.

## Commit as you go

- Commit each logical piece of work when it is done and the hooks pass. Don't
  leave a session's work in one large commit, or uncommitted.
- Say why in the message, not only what.
- Don't push, tag or release unless asked.

## Keep the docs up to date

Docs are part of the change, in the same commit. Before each commit, check:

- **`docs/backlog.md`**: tick off what you finished, and add what you found.
- **`docs/design.md`**: update it when a decision, the schema or the
  architecture changes. If you depart from it, change it and say why. Replace
  estimates with measurements when you have them.
- **This file**: update the commands, layout and current state when they change.

## Working style

- Verify before claiming. Run the tests, and look at the app in a browser for
  anything visual. Say what you couldn't check.
- Ask before adding a dependency to the UI crate that noticeably grows the
  first download. Note wasm size changes in the commit message.
- Write docs and UI text in plain British English, with short sentences.
