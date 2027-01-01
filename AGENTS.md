# AGENTS.md

Guidance for AI coding agents (and people) working on Cavy.

## What this project is

A static website where people fill in a form, watch their CV or cover letter update live, and
take it away as a PDF, a Word file, a JSON file, a share link or a zip of Typst sources. They
can keep several documents.
There is no server: Typst runs in the browser as wasm. The `cavy` command builds the
same documents from saved files.

- `docs/design.md`: architecture, decisions and their reasons. Read it first.
- `docs/backlog.md`: what to do next, in order.

Current state: a test version is live at <https://craftwork4498.github.io/cavy/>.
It shows the latest release, not `main`. Version 1 of the file and link formats is frozen.

## Layout

| Path | What |
|------|------|
| `crates/cavy-core` | Data model, Markdown subset, Typst generator, Word writer (`docx.rs`), JSON Resume (`json_resume.rs`), spelling and grammar (`prose.rs`, `spell.rs`), writing hints (`hints.rs`), copying and linking between CVs (`copy.rs`, `links.rs`), design options (`look.rs`), share codec, zip. No browser code |
| `crates/cavy-render` | Runs Typst over in-memory files; tests from CV data to finished pages |
| `crates/cavy-worker` | `cavy-render` as plain wasm, called by `worker.js` |
| `crates/cavy-speller` | The spelling checker as plain wasm, also called by `worker.js`, and only when asked for |
| `crates/cavy-cli` | The `cavy` command, which is also its crate's name. `config.rs` reads `cavy.toml`. Its README is what crates.io shows |
| `crates/cavy-web` | The Leptos app. `app.rs` is the frame and address handling, `documents.rs` the list, `library.rs` storage; `crypto.rs` link passwords; `store.rs` holds the open document, undo and autosave; `editor.rs` the screen around it; `form.rs` and `letter.rs` the forms, built from `fields.rs`; `look.rs` the design card; `spelling.rs` the spelling dialog; `follow.rs` links the form and the preview |
| `crates/cavy-core/template/` | The designs (`cv.typ`, `letter.typ`), fonts, and the other files that go in the zip |
| `scripts/post-build.sh` | Run by trunk: builds the engine and the spelling checker, and adds `/share/` and the list of files in `sw.js`, which makes the site work offline |
| `licences/` | Licences that libraries leave out, and what to do when the check fails. `scripts/licences.mjs` writes the full list |
| `e2e/` | Browser tests with Playwright |

## Rules that must hold

1. **CV data stays in the browser.** No analytics, no third-party requests, and
   never put CV data in a URL path or query string. Share links use the
   fragment (`#`), which browsers do not send to the server.
2. **One pipeline.** The preview, the PDF and the zip all come from the same
   generated Typst files. Never add a second renderer for the preview. The Word
   export is separate and simpler, and is only ever a download.
3. **User text is data, not code.** Everything typed into the form is escaped
   before it reaches Typst. Share links and JSON files are untrusted input.
4. **Old files keep opening.** Never change `crates/cavy-core/tests/fixtures/`. A new
   optional field is fine. Any other change to the JSON needs a version bump, a
   migration and a new folder of fixtures.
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
mise run test      # all tests except the browser ones
mise run web       # serve the app on :8080, rebuilding on changes
mise run build     # build the site into dist/
mise run e2e:setup # install the test browsers, once
mise run e2e       # tests of dist/ in Firefox and Chromium, so build first
mise run check     # every git hook on all files
mise run licences  # update the licences file, after changing Cargo.lock
mise run lint:msrv # check the command with the oldest Rust it supports
mise run release:check # package the crates as crates.io would, uploading nothing
mise run tag 0.2.0 # release the command (see docs/releasing.md); only when asked
```

Hooks are defined in `prek.toml` and run by
[prek](https://prek.j178.dev). Formatting, spelling and clippy run on commit,
tests on push. Don't bypass them with `--no-verify`; fix what they report.

The browser tests are not a hook, so run them after changing `cavy-web`. They
leave screenshots in `e2e/shots/`; look at them after a visual change. CI also runs
them in WebKit, which needs Ubuntu. To do that elsewhere, use Playwright's container
image, as CI does.

CI (`.github/workflows/ci.yml`) runs all of these on `main` and pull requests, but
deploys nothing. The site goes live with a release (`docs/releasing.md`), from the same
workflow that tests it (`site.yml`). CI skips the site if only the docs, the command's code
or the release workflows changed. It keeps the built Typst engine and
spelling checker between runs, so if either starts to depend on something new, add that to
its cache key.
Add new checks as mise tasks or hooks, so they run the same way locally.

## Things that are easy to get wrong

- **Text edits use `Store::type_in`, and structural ones `Store::change`.** Only
  the second rebuilds the form. Using it while typing would lose the cursor.
- **Leptos reuses elements when a view changes**, and a reused input keeps its old
  text. Put anything with inputs in a keyed `<For>`, as `app.rs` and `form.rs` do.
- **CVs and letters share code through `Doc` and `Editable`.** Put what both need
  there, not in a copy.
- **A `Doc` in memory always has its details filled in.** `own_details` says where
  they are saved.
- **People have data in their browsers now.** Migrate stored entries, as
  `library::migrate` does, rather than changing them.
- **Linked items have a copy in each CV.** Change other CVs only through `library.rs`, and
  keep anything a CV decides for itself, such as what is hidden, out of `plain()`.
- **The preview must survive half-filled forms.** Test new fields left empty.
- **Changing `crypto.rs` or the layout in `share.rs` breaks existing links.** Add a
  new link version instead.
- **The released page has a Content Security Policy** (`scripts/post-build.sh`), but
  `mise run web` doesn't. Test new scripts, styles or requests in a release build.
- **Only release builds have the service worker.** The browser tests block it, except the one about
  working offline.
- **Field ids are shared.** `typst.rs` in `cavy-core` names fields by their id in the
  form, such as `s0-e1-title`. Change both together, and pass text to the design with
  `content`, not `string`, or clicks on it won't find its field.
- **A new field needs adding to the Word export and JSON Resume too.** They don't use the Typst
  files, so nothing fails if it is left out.
- **A new font** needs its files and licence in `template/fonts`, and adding to `look.rs`,
  `project.rs` and `licences/index.json`.
- **Published crates can only use files inside their own folder.** That is why `template/` is
  in `cavy-core`. `mise run release:check` finds mistakes. See `docs/releasing.md`.
- **The fonts and the spelling checker are behind the `fonts` and `spell` features of
  `cavy-core`.** Never turn them on for `cavy-web`, which downloads both separately.
- **A new field with sentences in it needs adding to `prose.rs`**, or it is never checked.
- **Upgrading Typst** means changing the version in `cavy-render`, `mise.toml` and
  `crates/cavy-core/template/mise.toml` together.
- **Anything parsing user text must be linear.** A share link can contain up to
  1 MB of hostile text (see `hostile_input_is_fast`).

## Commit as you go

- Commit each logical piece of work when it is done and the hooks pass. Don't
  leave a session's work in one large commit, or uncommitted.
- Say why in the message, not only what.
- Don't push, tag, release or publish unless asked. A published version can't be deleted.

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
