# Design

Status: draft, 29 December 2026. Nothing here is built yet, apart from the
throwaway spike described under [Typst in the browser](#typst-in-the-browser).

## Goal

Someone who has never heard of Typst can open a web page, fill in a form, see
their CV take shape, and leave with a good PDF. They can come back to it later,
send it to a friend, or take the Typst sources and carry on without us.

**Not goals:** accounts, server-side storage, a drag-anything layout editor, or
a general Typst editor (typst.app already does that well).

## Decisions

| Decision | Choice | Why |
|----------|--------|-----|
| Site | Static, no backend | Free to host, and CVs are personal data we never want to hold |
| Hosting | GitHub Pages | Free, simple, and already used for the owner's other projects |
| Licence | MIT, for the app and the template | Friends can reuse either freely |
| UI | Leptos CSR, built with trunk | Works as static files, shares Rust types with the generator, and matches the owner's other projects |
| Rendering | The real Typst compiler, as wasm | The preview is the PDF, not an approximation of it |
| Typst input | Generated `.typ` files | The zip contains exactly what was previewed, and people can read and edit it |
| Saved format | Versioned JSON | Easy to inspect, and serde does the work |
| Share link | Compressed JSON in the URL fragment | Needs no storage, and the server never sees it |

The main alternative was TypeScript with typst.ts. Its UI libraries are more
mature, but it would split the data model across two languages and add a
wrapper between us and the Typst version we ship.

## Architecture

```text
 main thread (small wasm)               web worker (large wasm, loads after)
┌──────────────────────────────┐       ┌──────────────────────────────┐
│ form ─► Cv ─► Typst files ───┼──────►│ Typst compiler + fonts       │
│         │         │          │       │                              │
│         │         └─► zip    │◄──────┼─ SVG pages / PDF / errors    │
│         ├─► JSON file        │       └──────────────────────────────┘
│         ├─► share link       │
│         └─► localStorage     │
└──────────────────────────────┘
```

Planned workspace:

| Crate | Contents | Depends on |
|-------|----------|------------|
| `cavy-core` | Data model, validation, migrations, Typst generation, share codec, zip | No browser or Typst crates, so tests are fast |
| `cavy-render` | A Typst `World` over in-memory files; SVG and PDF export | `typst`, `typst-layout`, `typst-svg`, `typst-pdf` |
| `cavy-worker` | Worker entry point around `cavy-render` | `cavy-render` |
| `cavy-web` | The Leptos app | `cavy-core` |

`template/` will hold the design files (`cv.typ`, `letter.typ`), fonts and
licences, copied from the existing shareable CV template. This repo then
becomes their home.

Compiling runs in a worker so that typing never stutters, and so that the form
is usable while the compiler is still downloading. Requests carry a number, and
the UI drops any reply older than the newest one it has shown. If a compile
fails, the last good preview stays up with a message.

## Typst in the browser

This was the main risk, so it was tested first. The spike compiled the existing
template with the `typst` 0.15.1 crates for `wasm32-unknown-unknown`, and ran it
in Node 26 on the owner's laptop:

| Measure | Result |
|---------|--------|
| wasm size, including 2.5 MB of fonts | 29.0 MB raw, 9.9 MB gzip, 7.1 MB brotli |
| First render, including font loading | 90 ms |
| Render after editing one bullet | 7 to 12 ms |
| PDF export | 26 ms, 61 KB file |
| Text compared with the native Typst CLI | Identical |
| JavaScript imports needed | None |

So rendering on every keystroke is realistic with a short debounce. The cost is
the first download. GitHub Pages serves wasm with gzip but not brotli (checked
29 December 2026), so expect about 9.9 MB. We handle that by loading it in the
worker after the form, showing progress, and caching it.

Not yet tested: a real browser, phones, and `wasm-opt`. The build used
`opt-level = "s"`, LTO and one codegen unit.

The preview is one SVG per page, shown through `<img>` with a blob URL. That
isolates it from the page's styles and scripts. The PDF is exported only when
asked for.

## Data model

A CV is a header plus an ordered list of sections, which mirrors the template.
Illustrative shape:

```json
{
  "format": "cavy",
  "version": 1,
  "name": "Sam Taylor",
  "contact": ["sam.taylor@example.com", "Exampleton, England"],
  "profile": "Senior Software Engineer with ...",
  "sections": [
    {
      "title": "Employment",
      "kind": "employment",
      "employers": [
        {
          "company": "Northwind Example Systems Ltd",
          "roles": [
            {
              "title": "Senior Software Engineer",
              "from": "2024-04",
              "until": "present",
              "bullets": ["Lead a team of five ..."]
            }
          ]
        }
      ]
    },
    { "title": "Interests", "kind": "text", "text": "Bouldering ..." }
  ]
}
```

| Section kind | Used for | Template function |
|--------------|----------|-------------------|
| `employment` | Employers, each with one or more roles | `cv.employer`, `cv.role` |
| `entries` | Projects, education, publications, volunteering, certificates | `cv.entry` |
| `skills` | Labelled lists | Bold label and text |
| `text` | Interests, or anything else | Paragraphs |

- Any section can be renamed, reordered, hidden, or started on a new page. Hiding
  keeps the data, for a role that hasn't started or a CV tailored to one job.
- Dates are a month (`2024-04`), a year (`2021`), `present`, or free text.
- An entry has an optional note after its dates, such as "Distinction" or
  "valid to Oct 2029". This is `date2` in the template.
- An unknown newer `version` gives a clear message instead of a partial import.

### Text formatting

Descriptions accept a small Markdown subset: `**bold**`, `*italic*` and
`[text](https://...)`. Everything else is literal. The generator parses this and
escapes the rest, so `C#`, `$5`, `a_b` and `//` appear as typed. Links are
limited to `http`, `https` and `mailto`.

There is no raw Typst field. A form field that accepts code would let one typo
break the whole CV, and would let a share link run Typst its reader never saw.
People who want to edit the Typst can take the zip.

## Getting your CV out, and back in

**PDF.** The main button. Named after the person, for example
`Sam-Taylor-CV.pdf`.

**JSON.** Downloads `Sam-Taylor.cavy.json`. Import accepts it by file picker or
drag and drop, and asks before replacing existing work.

**Zip.** A complete project with the same layout as the current template:
`main.typ`, `cv.typ`, `content/*.typ`, `fonts/`, `mise.toml`, a README covering
typst.app and local builds, licences, and `cv.json` for re-import.

**Share link.** `/share/#1.<payload>`, where `1` is the codec version and the
payload is the JSON, raw DEFLATE compressed, then base64url encoded. Plain
base64 was the first idea, but compression more than halves the length. As a
rough guide, the text of the example CV is 2,500 characters compressed against
5,200, and that of a full two-page CV is 3,900 against 8,700.

- The data follows `#` because browsers don't send that part to the server. A
  plain `/share/<data>` path would put CVs in the host's logs and could exceed
  its URL limit.
- The build must also publish the app at `share/index.html`, because a static
  host has no routing.
- Opening a link shows a read-only view with "Edit a copy". It never overwrites
  the visitor's own saved CV.
- Anyone with the link can read the CV, and it can't be withdrawn. The share
  dialog says so, and offers to leave out phone and email.
- A link is a snapshot, so later edits need a new link.
- Some chat apps cut long links. Warn above a length to be set by testing, and
  suggest the JSON file.
- Decompression stops at a fixed size, so a hostile link can't exhaust memory.

**Autosave.** The current CV is saved in `localStorage`, with a visible "Clear
my data" button for shared computers.

## Interface

Wide screens show the form on the left and the live preview on the right.
Narrow screens switch between Edit and Preview tabs.

- Start with the example CV, a blank one, or an import. Never an empty page.
- Sections are collapsible cards. Reorder by dragging, or with up and down
  buttons that also work from a keyboard.
- Bullets behave like a list editor: Enter adds one, Backspace on an empty one
  removes it, and pasting several lines makes several bullets.
- Undo and redo cover every change, so delete doesn't need a confirmation.
- The page count is always visible, because length matters in a CV.
- Hints sit beside the field and are short, for example "Start with what you
  did, then the result."
- Target WCAG 2.2 AA: real labels, visible focus, full keyboard use, and light
  and dark themes. The CV preview stays white.

## Testing

- **Generator:** snapshot tests of the Typst output, plus property tests that
  any typed text compiles and comes out of the document unchanged.
- **Parity:** the example JSON must produce the same PDF text as the existing
  template, and an unpacked zip must build with the pinned `typst` CLI.
- **Compatibility:** every released schema and share codec version has a
  fixture that must keep opening.
- **Share codec:** round trips, and fuzzing of malformed and oversized input.
- **Browser:** end-to-end checks of edit, preview, export and import.

## After the MVP

**Cover letters.** A second document that reuses the name and contact details,
based on the template's `letter.typ`.

**Spelling and grammar.** [Harper](https://writewithharper.com) is written in
Rust, is Apache-2.0 licensed and runs locally, so CV text still never leaves the
browser. It should load on demand in its own worker, default to British English,
and offer a personal dictionary: CVs are full of names and jargon that a checker
flags wrongly. Its effect on download size has not been measured.

## Open questions

1. **Domain.** The name is Cavy: a small animal with "CV" hidden in it. By default
   the site is `craftwork4498.github.io/cavy/`, so asset and share URLs must
   allow for a base path. Decide before release whether to use a custom domain,
   since share links depend on the address.
