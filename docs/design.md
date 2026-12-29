# Design

Status: built and working locally, 29 December 2026. Not yet released. What is
left to do is in [backlog.md](backlog.md).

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
| Several documents | One `localStorage` entry each, no index | Nothing to fall out of step, and two tabs can't overwrite a shared list |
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

The workspace:

| Crate | Contents | Depends on |
|-------|----------|------------|
| `cavy-core` | Data model, validation, migrations, Typst generation, share codec, zip | No browser or Typst crates, so tests are fast |
| `cavy-render` | A Typst `World` over in-memory files; SVG and PDF export | `typst`, `typst-layout`, `typst-svg`, `typst-pdf` |
| `cavy-worker` | Worker entry point around `cavy-render` | `cavy-render` |
| `cavy-web` | The Leptos app | `cavy-core` |

`template/` holds the design (`cv.typ`), fonts and licences, which began as the
owner's shareable CV template. The design has since changed to cope with missing
fields, because a half-filled form must still compile.

Compiling runs in a worker so that typing never stutters, and so that the form
is usable while the compiler is still downloading. The UI sends one render at a
time and remembers only the newest change made meanwhile. If a compile fails, the
last good preview stays up with a message. If the engine crashes, the worker
starts a fresh one.

Typing updates the data without touching the form. Changes to its shape, such as
adding a role, rebuild the whole form from the data and restore the focus and
scroll position. That is simpler than tracking each item, and fast enough.

## Typst in the browser

This was the main risk, so a throwaway spike tested it first. It compiled the existing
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

The app as built, with fonts fetched separately, downloads (gzip): 0.3 MB for
the form, 8.8 MB for the engine, and 2.5 MB of fonts before compression. In
Firefox, served locally, the first preview appears about 2.5 seconds after
choosing the example, with several tests running at once. `wasm-opt` made the
spike slightly larger after gzip, so the engine doesn't use it. Real phones and
slow connections are still untested.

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
| `skills` | Labelled lists, as lines or columns | `cv.skills`, `cv.skill-columns` |
| `text` | Interests, or anything else | Paragraphs |

- Any section can be renamed, reordered, hidden, or started on a new page. Hiding
  keeps the data, for a role that hasn't started or a CV tailored to one job.
- Skills show one line per category by default, because software that reads CVs
  can mix up the text of columns. Two or three columns, with a bullet per skill, are
  optional.
- Dates are a month (`2024-04`), a year (`2021`), `present`, or free text.
- An entry has an optional note after its dates, such as "Distinction" or
  "valid to Oct 2029". This is `date2` in the template.
- An unknown newer `version` gives a clear message instead of a partial import.

### Documents and shared details

The browser keeps any number of documents. Beside the CV, each stores a title,
when it was edited, and whether it has its own details. None of these are in saved
files or share links: a title like "Backup plan CV" is private.

The name and contact details are shared. They are stored once and filled in when a
document is opened, so a new phone number reaches every document. A document can
have its own details instead, as one block: overriding single fields would make it
hard to tell where each came from. The form says which applies, beside the fields.

- Exports always contain the details in use, so they work anywhere.
- The example's details never become the shared ones.
- Opening a file sets the shared details only if there are none. Otherwise a file
  with different ones keeps its own. "Edit a copy" of a shared CV never sets them,
  since it is usually someone else's.
- If another tab changes the shared details, open documents follow. If it changes
  the same document, a message offers to load the latest.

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

**JSON.** Downloads a file named after the document, such as
`Engineer-CV.cavy.json`. Import, by file picker or drag and drop, always adds a
document and never replaces one.

**Backup.** One JSON file with every document and the shared details. Opening it
adds whatever isn't already there.

**Zip.** A complete project with the same layout as the current template:
`main.typ`, `cv.typ`, `content/*.typ`, `fonts/`, `mise.toml`, a README covering
typst.app and local builds, licences, and `cv.cavy.json` for re-import.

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
- Opening a link shows a read-only view with "Edit a copy", which adds a document
  and leaves the visitor's own alone.
- Anyone with the link can read the CV, and it can't be withdrawn. The share
  dialog says so, and leaves out email and phone unless asked not to. Hidden
  items are always left out.
- A link is a snapshot, so later edits need a new link.
- Some chat apps refuse or cut long links. The dialog warns above 2,000
  characters, which is Discord's message limit. Even the example CV is just over.
- Decompression stops at a fixed size, so a hostile link can't exhaust memory.

**Autosave.** Every change is saved in `localStorage` straight away, with a
visible "Clear my data" button for shared computers.

## Interface

Wide screens show the form on the left and the live preview on the right.
Narrow screens switch between Edit and Preview tabs.

- The first visit offers the example CV, a blank one, or a file. Later visits
  reopen the last document, so people with one CV can ignore the rest.
- The Documents page lists every document, the shared details and backups. The
  address says what is open, so the browser's Back button works.
- Deleting a document offers undo instead of asking first.
- Sections are collapsible cards. Reorder by dragging, or with up and down
  buttons that also work from a keyboard.
- Bullets behave like a list editor: Enter adds one, Backspace on an empty one
  removes it, and pasting several lines makes several bullets.
- Undo and redo cover every change, so delete doesn't need a confirmation.
- Colours follow the owner's Byte Baker (dark) and Bandicoot (light) projects,
  with amber as the accent. The theme follows the system unless changed.
- The page count is always visible, because length matters in a CV.
- Hints sit beside the field and are short, for example "Start with what you
  did, then the result."
- Target WCAG 2.2 AA: real labels, visible focus, full keyboard use, and light
  and dark themes. The CV preview stays white.

## Testing

- **Generator:** unit tests of the Typst output, plus thousands of random strings
  that must compile and come out of the document unchanged.
- **Parity:** the example JSON must produce the same text as the original
  hand-written template, and an unpacked zip must build with the `typst` CLI.
- **Compatibility:** every released schema and share codec version has a
  fixture that must keep opening.
- **Share codec:** round trips, and malformed, altered and oversized input.
- **Browser:** end-to-end checks in Firefox of editing, preview, every export,
  import, share links and a phone-sized screen.

## After the MVP

**Cover letters.** Another kind of document, based on the template's `letter.typ`,
using the shared details:

1. *The job*: company, title and optional reference, which fill in the subject and
   the document's name.
2. *To*: contact name and address, both optional. The greeting and sign-off follow
   ("Yours sincerely" to a named person), and can be edited.
3. *Your letter*: one large text box with short tips. It starts with prompts in
   `[brackets]`, and Cavy warns before download if any are left.

The date is today's unless set. Letters have no share links: a PDF suits them
better.

**Spelling and grammar.** [Harper](https://writewithharper.com) is written in
Rust, is Apache-2.0 licensed and runs locally, so CV text still never leaves the
browser. It should load on demand in its own worker, default to British English,
and offer a personal dictionary: CVs are full of names and jargon that a checker
flags wrongly. Its effect on download size has not been measured.

## Address

There is no custom domain for now, so the site will be at
`craftwork4498.github.io/cavy/`. Every asset and share URL is relative, so it also
works at any other address. Moving later would break existing share links unless
the old address redirects.
