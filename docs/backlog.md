# Backlog

Work from the top. Each milestone leaves something usable. Tick items off in
the commit that finishes them, and add anything you discover. The reasons are
in [design.md](design.md).

## M0: Foundations

- [x] Prove that Typst runs in wasm, and measure size and speed
- [x] mise environment, prek hooks, AGENTS.md, design and backlog
- [x] Replace the placeholder crate with the workspace in the design
- [x] Copy the shareable template and fonts into `template/` (now in `cavy-core`), with licences
      (copyright line: craftwork4498, as in `LICENSE`)
- [x] CI: run the hooks, tests and wasm lint on every push
- [x] MIT licence
- [x] README with a short description and how to run it

## M1: From data to PDF, without a UI

- [x] `Cv` types with serde, a schema version and validation
- [x] Example CV (Sam Taylor) as JSON, equivalent to the template
- [x] Parser for the Markdown subset, and Typst escaping, with property tests
- [x] Generate `main.typ` and `content/*.typ` for all four section kinds
- [x] `cavy-render`: in-memory `World`, SVG pages and PDF
- [x] Parity test against the original template's PDF text

**Done when** a native test turns the example JSON into the same CV as today's
template.

## M2: Live editor

- [x] GitHub Pages workflow, and a release wasm build in CI, once there is an app
- [x] Leptos app shell with form and preview, and Edit/Preview tabs when narrow
- [x] Typst worker: load progress, numbered requests, keep the last good preview
- [ ] Measure load time on a real phone and a slow connection
- [x] Forms for the header and profile, employment, entries, skills and text
- [x] Optional 2 or 3 column layout for skills
- [x] Month and year date input, with "Present" and free text
- [x] Bullet list editor, including multi-line paste
- [x] Add, rename, reorder, hide and delete sections; page break before
- [x] Undo and redo
- [x] Autosave, and "Clear my data"
- [x] Download PDF

**Done when** a friend can make a CV unaided and download the PDF.

## M3: Save, share and take away

- [x] JSON export and import, by picker and drag and drop
- [x] Share codec with a size limit, version prefix and damage tests
- [x] `/share/` read-only view with "Edit a copy"
- [x] Share dialog: privacy note, option to omit contact details, length warning
- [x] Zip export with README, fonts, licences and `cv.json`
- [x] Test that an exported zip builds with the Typst CLI
- [x] Check by hand that an exported zip works on typst.app

## M4: First release (MVP)

- [x] Choose a name
- [x] Decide on a custom domain: none for now
- [x] Create the GitHub repo, turn on Pages, and check the first deployment
- [x] Strict Content Security Policy, with no third-party requests
- [x] Accessibility pass: keyboard, contrast, narrow screens and automatic checks
- [x] Test in the engines of Firefox, Chrome and Safari, including phone sizes
- [ ] Try it by hand in real Safari, on an iPhone and an Android phone, and with a
      screen reader
- [x] Freeze schema version 1, for CVs and letters, and share codec versions 1 and
      2, with fixtures
- [x] Privacy note in the app
- [x] Show a warning when a document is changed in another tab
- [x] Several documents, with shared details that each can override
- [x] Back up and restore everything
- [x] Password-protected share links

## M5: After the MVP

- [x] Cover letters
- [x] Click the page to go to its field, and mark the field in use on the page
- [x] Word export
- [x] Open the Word export by hand in Word, Google Docs and LibreOffice
- [ ] Open the Word export by hand in Apple Pages
- [x] Copy jobs, items and sections from another CV
- [x] Collapse or expand every section at once
- [x] Linked items: change a job in one CV and it changes in the others (see the design)
  - [x] "Keep them in sync" in the copying dialog, with copy as the default
  - [x] A label saying which CVs share an item, and a way to unlink it
  - [x] Hide single bullets in one CV, so that each can pick from the same job
  - [x] Undo, backups, deleting, and the same item open in two tabs
- [x] Faster CI: reuse the engine, test the browsers side by side in Playwright's container
- [x] A `cavy` command that builds PDF and Word files from Cavy files
- [x] `mise run tag` to release it, with ready-made programs for Linux, macOS and Windows
- [x] Show the licences of everything we include, and check new ones
- [x] First release: published by hand, with instructions in the README
- [x] Deploy the site only with a release, after the browser tests pass
- [ ] See the next release publish itself, as trusted publishing hasn't been used yet
- [x] Measure what Harper would cost (see the design)
- [x] Spelling and grammar checking with Harper, on the site and as `cavy check`
- [x] Decide whether Harper's language models are all right to ship (yes: see the design)
- [ ] Try the spelling checker on real phones, as it needs a lot of memory
- [x] Settings for the command in `cavy.toml`
- [ ] Put the site's personal dictionary in backups, and offer it as a `cavy.toml`
- [ ] Maybe: name and contact details in `cavy.toml`, only to fill in ones left blank
- [ ] Read-only view of the generated Typst files

## Later

- [x] Design options: font, text size, margins, accent colour
- [x] More templates: two more layouts
- [x] Offline use (service worker)
- [ ] Make it installable as an app, which needs a manifest and PNG icons
- [x] JSON Resume import and export
- [x] Writing hints, such as very long bullets or a CV over two pages
- [ ] Interface translations, and month names in other languages
