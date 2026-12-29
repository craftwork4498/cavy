# Backlog

Work from the top. Each milestone leaves something usable. Tick items off in
the commit that finishes them, and add anything you discover. The reasons are
in [design.md](design.md).

## M0: Foundations

- [x] Prove that Typst runs in wasm, and measure size and speed
- [x] mise environment, prek hooks, AGENTS.md, design and backlog
- [ ] Replace the placeholder crate with the workspace in the design
- [ ] Copy the shareable template and fonts into `template/`, with licences
      (copyright line: craftwork4498, as in `LICENSE`)
- [x] CI: run the hooks, tests and wasm lint on every push
- [x] MIT licence
- [x] README with a short description and how to run it

## M1: From data to PDF, without a UI

- [ ] `Cv` types with serde, a schema version and validation
- [ ] Example CV (Sam Taylor) as JSON, equivalent to the template
- [ ] Parser for the Markdown subset, and Typst escaping, with property tests
- [ ] Generate `main.typ` and `content/*.typ` for all four section kinds
- [ ] `cavy-render`: in-memory `World`, SVG pages and PDF
- [ ] Parity test against the original template's PDF text

**Done when** a native test turns the example JSON into the same CV as today's
template.

## M2: Live editor

- [ ] GitHub Pages workflow, and a release wasm build in CI, once there is an app
- [ ] Leptos app shell with form and preview, and Edit/Preview tabs when narrow
- [ ] Typst worker: load progress, numbered requests, keep the last good preview
- [ ] Measure load time in real browsers and on a phone; try `wasm-opt`
- [ ] Forms for the header and profile, employment, entries, skills and text
- [ ] Month and year date input, with "Present" and free text
- [ ] Bullet list editor, including multi-line paste
- [ ] Add, rename, reorder, hide and delete sections; page break before
- [ ] Undo and redo
- [ ] Autosave, and "Clear my data"
- [ ] Download PDF

**Done when** a friend can make a CV unaided and download the PDF.

## M3: Save, share and take away

- [ ] JSON export and import, by picker and drag and drop
- [ ] Share codec with a size limit, version prefix and fuzz tests
- [ ] `/share/` read-only view with "Edit a copy"
- [ ] Share dialog: privacy note, option to omit contact details, length warning
- [ ] Zip export with README, fonts, licences and `cv.json`
- [ ] Test that an exported zip builds with the Typst CLI
- [ ] Check by hand that an exported zip works on typst.app

## M4: First release (MVP)

- [x] Choose a name
- [ ] Decide whether to use a custom domain (open question in the design)
- [ ] Strict Content Security Policy, with no third-party requests
- [ ] Accessibility pass: keyboard, screen reader and contrast
- [ ] Test in Firefox, Chrome and Safari, including mobile
- [ ] Freeze schema version 1 and share codec version 1 with fixtures
- [ ] Privacy note in the app

## M5: After the MVP

- [ ] Cover letters
- [ ] Spelling and grammar checking with Harper: measure its size, then add it
      with British English and a personal dictionary
- [ ] Read-only view of the generated Typst files

## Later

- [ ] Several saved CVs, and duplicating one to tailor it to a job
- [ ] Design options: font, text size, margins, accent colour
- [ ] More templates
- [ ] Offline use (service worker)
- [ ] JSON Resume import and export
- [ ] Writing hints, such as very long bullets or a CV over two pages
- [ ] Interface translations, and month names in other languages
