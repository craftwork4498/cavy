# Design

Status: a test version is live, 29 December 2026. Not yet released. What is
left to do is in [backlog.md](backlog.md).

## Goal

Someone who has never heard of Typst can open a web page, fill in a form, see
their CV or cover letter take shape, and leave with a good PDF. They can come back to it later,
send it to a friend, or take the Typst sources and carry on without us.

**Not goals:** accounts, server-side storage, a drag-anything layout editor, or
a general Typst editor (typst.app already does that well).

## Decisions

| Decision | Choice | Why |
|----------|--------|-----|
| Site | Static, no backend | Free to host, and CVs are personal data we never want to hold |
| Hosting | GitHub Pages | Free, simple, and already used for the owner's other projects |
| Deploying the site | Only with a release of the command | The command can always open what the site saves |
| Licence | MIT, for the app and the template | Friends can reuse either freely |
| UI | Leptos CSR, built with trunk | Works as static files, shares Rust types with the generator, and matches the owner's other projects |
| Rendering | The real Typst compiler, as wasm | The preview is the PDF, not an approximation of it |
| Typst input | Generated `.typ` files | The zip contains exactly what was previewed, and people can read and edit it |
| Saved format | Versioned JSON | Easy to inspect, and serde does the work |
| Several documents | One `localStorage` entry each, no index | Nothing to fall out of step, and two tabs can't overwrite a shared list |
| Share link | Compressed JSON in the URL fragment | Needs no storage, and the server never sees it |
| Word export | Our own small writer, with its own simple layout | Typst can't write Word files, and a converter would be a large download |
| Link passwords | PBKDF2 and AES-GCM from the browser's Web Crypto | Well tested, and adds nothing to the download |

The main alternative was TypeScript with typst.ts. Its UI libraries are more
mature, but it would split the data model across two languages and add a
wrapper between us and the Typst version we ship.

## Architecture

```text
 main thread (small wasm)               web worker (large wasm, loads after)
┌──────────────────────────────┐       ┌──────────────────────────────┐
│ form ─► Doc ─► Typst files ──┼──────►│ Typst compiler + fonts       │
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

A document is a `Cv` or a `Letter`. Both implement `Doc` in `cavy-core`, so storage,
undo, preview and exports are written once. `Editable` in `cavy-web` adds what differs
on screen: the form, the menu items and whether it can be shared.

`crates/cavy-core/template/` holds the designs (`cv.typ` and `letter.typ`), fonts and licences, which
began as the owner's shareable templates. The CV design has since changed to cope with missing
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

The app as built, with fonts fetched separately, downloads (gzip): 0.4 MB for
the form, 8.8 MB for the engine, and 2.8 MB of fonts before compression. In
Firefox, served locally, the first preview appears about 2.5 seconds after
choosing the example, with several tests running at once. `wasm-opt` made the
spike slightly larger after gzip, so the engine doesn't use it. Real phones and
slow connections are still untested.

The preview is one SVG per page, shown through `<img>` with a blob URL. That
isolates it from the page's styles and scripts. The PDF is exported only when
asked for.

### Following between the form and the page

Clicking the page goes to the field behind it, and going to a field marks its place on
the page. Nothing is added to the Typst files for this, so the zip stays clean:

1. The generator notes which part of each file came from which field (`File::fields`).
2. Typst remembers the source of every piece of text. The engine returns those, with
   their positions, beside the pages (`Renderer::marks`).
3. `places.rs` joins the two. Clicks take the nearest place, if one is close.

- Typst only traces content, not strings, so titles are passed as `[Title]`. The name
  has to be a string, for the PDF's title, and is matched by where the design shows it.
- Dates can't be traced at all. They belong to the title before them.
- A letter's text is one field, so its places also hold the paragraph.
- The preview scrolls once for each field, and only if its place is out of view, so
  that it doesn't fight someone reading elsewhere.
- It is a shortcut for the mouse and touch. The form alone is enough for everyone else.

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
- Version 1 is frozen, for files, stored documents, backups and both kinds of share
  link. `crates/cavy-core/tests/fixtures/` has examples that must always open. New
  optional fields don't need a new version; anything else does.
- An unknown newer `version` gives a clear message instead of a partial import.

### Cover letters

A letter has its own format, `"cavy-letter"`, with the same version number. The form
has four parts: the job, who it's to, the letter, and your details.

- The company and job title fill in the subject, and the document's title until it
  is renamed. They also replace `[company]` and `[job title]` in the text, so a copied
  letter needs less editing.
- The greeting, sign-off and date can be left empty. The greeting follows the
  recipient's name, and the sign-off follows the greeting: "Yours sincerely" to a
  named person, otherwise "Yours faithfully". The date is today's. The fields show what
  will be used.
- A new letter starts with prompts in `[brackets]`. Cavy lists any that are left
  before making the PDF, but doesn't insist.
- Letters aren't tied to a CV. They share its details the same way as any document.
- There are no share links for letters: a PDF suits them better.

### Documents and shared details

The browser keeps any number of documents. Beside its content, each stores a title,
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

### Hidden items

Sections, jobs, roles, dated items and single bullets can be hidden, so one CV can hold
more than it shows. Hidden parts are greyed in the form, stay in saved files, and
are left out of PDFs, Word files and share links.

A role's bullets are saved as plain text, as they always were, with the positions of
hidden ones in an optional `hidden_bullets` beside them. So version 1 still holds.

### Copying between CVs

"Copy from another CV" offers the jobs, dated items or skills that suit a section, or
whole sections. `copy.rs` in `cavy-core` decides what to offer and where it goes.

- The other CVs are the library. A separate one of saved sections would be a second
  place to keep tidy.
- Anything this CV already has is left out, and what several have is offered once,
  naming the others.
- Copies fill empty boxes first, so a new CV isn't left with a blank job.
- The buttons appear only when there is another CV.

Copies are separate, unless "Keep them in sync" is ticked. Copying is the default,
because a link can quietly change a CV that has already been sent.

### Design options

`look` in a document holds its layout, font, text size, margins and colour. `look.rs` in
`cavy-core` has the choices, and `cv.typ` takes them as arguments.

- Only what differs from the usual design is saved, so old files look as they did, and files
  that use none of it are unchanged. Values that this version doesn't know count as the usual
  ones: a CV in the wrong font is better than one that won't open.
- It belongs to the document, not to the person, as someone may want a plain CV for one job and
  a coloured one for another. A new letter starts with the look of the CV it is for.
- The three layouts differ only in the header and the section headings, and have the same text
  in the same order, so software that reads CVs isn't affected. They are options in one `cv.typ`, not a file each, so
  anyone with the zip can switch too. Side columns were left out, as that software can mix them up.
- A colour too pale to read on white is darkened when printed, to a contrast of 4.5.
- There are two fonts, one without serifs and one with, as more would look too alike to be a real
  choice. Carlito is the usual one. It has the same widths as Calibri, so the PDF and the Word
  file break lines in much the same places. Libertinus Serif is for more traditional jobs, and
  comes with Typst. Both are under the Open Font License.
- Carlito is always there, for letters that Libertinus doesn't have. The page fetches Libertinus
  (1.2 MB) only when a document uses it. The command carries both.
- Version 0.1 used Noto Sans at 10 pt. Carlito is smaller for its size, and at 10.5 pt the example
  fills the same space.
- The Word export follows the font (Calibri or Cambria), size, margins, colour and centring. It has no
  band, which would need a table or a picture.
- The choices don't rebuild the form, so the focus stays on them. Undo works as for any change.

### Writing hints

`hints.rs` in `cavy-core` has a few simple rules: length, bullets that start with "Responsible
for" or "I", some bullets ending with a full stop and others not, missing start dates, and no
email address. They are listed beside the page count, closed until someone opens them.

- A rule only belongs there if it is rarely wrong and easy to explain. The example and a blank CV give no
  hints, which a test checks.
- Nothing is marked in the form, and a download is never held up. It is advice, not errors.
- Each leads to its field. The same advice about several places is listed once.
- They aren't in `cavy check`, whose exit code means that something is wrong.

### Linked items

A linked job or dated item reads the same in every CV that has it. `links.rs` in
`cavy-core` does the work.

- Whole employers and dated items can be linked, but not single roles, which lose
  their company, or sections, which vary most between CVs.
- Each CV keeps a full copy beside an optional `link` id. So exports don't change, and
  deleting one CV can't break another. There is no master copy.
- An edit is saved to the other CVs as it is made. Their "edited" dates stay.
- Where an item is and what is hidden stay with each CV. Without that, tailoring a CV
  would mean unlinking it.
- Bullets have no ids. The two versions are compared, and as edits arrive one at a time,
  whatever doesn't match exactly is what was edited. If an edit removes a bullet that
  another CV hides, it is remembered until the page is closed, so undo hides it again.
- A new bullet is shown in every CV.
- Items that were already the same can be linked where they are.
- Items linked with each other are offered once. Ones that only match are listed
  separately, as it matters which is chosen.
- A CV open in another tab follows without a warning. Its undo steps don't bring back
  text that was changed elsewhere since.
- A deleted CV catches up when it is put back. A backup keeps its own text: where
  that differs from what is here, its items get new links.
- Links never leave the browser, except in a backup. Files, share links and the
  zip leave them out, and any in a file or share link that is opened are dropped.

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
`Sam-Taylor-CV.pdf` or `Sam-Taylor-Cover-Letter-Acme.pdf`.

**Word.** In the File menu, for employers and agencies that insist on an editable
file. `docx.rs` in `cavy-core` writes it from the same data, without Typst.

- It is a second layout, so it won't match the PDF exactly, and pages may break in
  other places. The menu says it is simpler. It is never used for the preview,
  which must stay the same document as the PDF.
- It uses Word's own headings, lists and tab stops, and no tables or text boxes. That
  makes it easy to edit, and easy to read for software that sorts CVs. So skills
  are always a line per category, whatever columns the CV uses.
- The font is Calibri in place of Carlito, because Word files don't carry our fonts and nearly
  every copy of Word has it. Others substitute Carlito, which has the same widths.
- Word calls a whole file damaged over one bad character, so characters XML can't
  hold are dropped, and links are percent-encoded.
- There is no Word import. Cavy files are for coming back.
- It adds about 10 KB, compressed, to the first download.
- Checked against Word's published schema, and by hand in Word, Google Docs and LibreOffice.

**JSON.** Downloads a file named after the document, such as
`Engineer-CV.cavy.json`. Import, by file picker or drag and drop, always adds a
document and never replaces one.

**JSON Resume.** The [format](https://jsonresume.org) that several other tools share, for moving
a CV in or out. "Open a file" recognises it, and it is in the File menu and `cavy build`.

- It has fixed sections, while ours are whatever their titles say. So "Education" or "Talks" go
  to the section that fits, and other dated items count as projects. Text sections other than
  interests and references have no place there, and Cavy says which were left out.
- Formatting, links, notes on dates and the design don't survive, nor do dates that
  aren't a year or a month. It isn't for keeping a CV: Cavy files are.
- Jobs in a row at one company are joined into one with several roles. A job with no end
  date is a current one.
- The street address is only read if there is no town, as few CVs show one.
- There is no standard for letters.

**Backup.** One JSON file with every document and the shared details. Opening it
adds whatever isn't already there.

**Zip.** A complete project with the same layout as the current template:
`main.typ`, `cv.typ` or `letter.typ`, `content/*.typ`, `fonts/`, `mise.toml`, a README covering
typst.app and local builds, licences, and `data.cavy.json` for re-import.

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

**Password-protected link.** `/share/#2.<payload>`. The compressed JSON is encrypted
before it is encoded. The payload is the length of the encrypted data (4 bytes, big
endian), a salt (16), a nonce (12), then the data with its AES-GCM tag.

- The key comes from the password through PBKDF2 with SHA-256 and 600,000 rounds, as
  OWASP advises. Salt and nonce are new for every link. Argon2id would resist
  graphics cards better, but browsers don't have it built in. The version number
  leaves room to change.
- There is no server to limit guesses, so a weak password can be broken by anyone
  with the link. The dialog therefore suggests a random one (60 bits), and warns
  about any under 12 characters.
- The password is trimmed and put in Unicode NFC form, because keyboards differ in
  how they type accents. It is never stored or put in the link.
- The length shows when a link was cut short, which would otherwise look like a
  wrong password.
- The page says nothing about the CV until it is unlocked. The size of the link
  still hints at the size of the CV.
- A password doesn't expire, and a reader can still pass the CV on.
- Web Crypto needs HTTPS or `localhost`.

**Autosave.** Every change is saved in `localStorage` straight away, with a
visible "Clear my data" button for shared computers.

## Offline

`sw.js`, a service worker, keeps a copy of the site's files, so Cavy opens without a connection
after the first visit. Documents are in the browser anyway, and never go through it.

- It starts only once the engine has loaded. The browser then copies what it has just downloaded,
  rather than downloading it twice.
- Files with a hash in their name come from the copy. Everything else, including the page, comes
  from the network if there is one. So a release is seen straight away, and a mistake in the
  service worker can't trap people on an old version.
- The checker and the other font are kept once they have been used.
- `scripts/post-build.sh` lists the files in it, so each release has a new copy beside the old one. The old one
  goes when no tab is using it. The engine is copied across if it hasn't changed.
- `mise run web` has none, as old copies would confuse.

## Command line

`cavy build` turns saved Cavy files into PDF, Word or a Typst zip, with the same code as the
site. It suits scripts, and people who keep their CV in git.

- The crate is called `cavy`, like the command. `cavy-core` and `cavy-render` are published
  too, only because crates.io needs every dependency there. Their APIs aren't stable.
- `build` is a command of its own, to leave room for others. `licenses` is the only other one.
- The fonts are part of the program, so it needs no other files and no network.
- Files are named after the input, as Typst does, not after the person as on the site.
  A script needs to know the name in advance.
- The format comes from the output's name or `--format`. An unclear request, such as
  two results for one file, is refused before anything is written.
- Unfinished letters get a warning, not an error, as on the site.
- PDFs hold no creation time, so the same input gives the same file. A letter with no
  date is the exception, and `--date` fixes it.
- The date uses `jiff`, as the standard library can't tell the local date.

## Interface

Wide screens show the form on the left and the live preview on the right.
Narrow screens switch between Edit and Preview tabs.

- The first visit offers the example CV, a blank one, a cover letter, or a file. Later visits
  reopen the last document, so people with one CV can ignore the rest.
- The Documents page lists the CVs and letters, the shared details and backups. The
  address says what is open, so the browser's Back button works.
- Links to the source and the author's site are at the foot of the Documents page,
  which is also the first page a visitor sees. The editor has none, to leave the room
  for the CV.
- Deleting a document offers undo instead of asking first.
- Sections are collapsible cards. Reorder by dragging, or with up and down
  buttons that also work from a keyboard.
- "Collapse all" folds the sections and the jobs and items in them, which leaves an
  outline to reorder. Like all folding, it isn't saved.
- Clicking the preview goes to that field, opening its section if it is folded. The
  field in use is marked on the page. On a narrow screen, a tap returns to the form.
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
- The focus is never lost: closing a dialog or menu returns it, and a new page
  starts at its heading.
- The preview is pictures, so screen readers can't read it. The form and the PDF,
  which is tagged, hold the same text.
- A privacy note is linked from the foot of the Documents page.

## Security

CVs are private and share links are untrusted, so the released page has a strict
Content Security Policy. It allows only files from our own site, WebAssembly, and
trunk's one inline script, by its hash. `scripts/post-build.sh` adds it as a meta tag,
because GitHub Pages can't send headers. That has limits:

- A meta tag can't stop other sites putting ours in a frame.
- It doesn't cover the worker, which has only our own code and no access to the page.
- Every project at `craftwork4498.github.io` shares one origin, so each could read the
  others' storage. A custom domain would separate them.

The policy is left out of `mise run web`, whose reload script it would block.

## Licences of what we include

The site and the command contain about 420 libraries, and most licences ask for their text to
go with every copy. `scripts/licences.mjs` writes them all to one file from the exact versions
in `Cargo.lock`. The site shows it as a page, linked from the list of documents and the File
menu. The command prints it, and the ready-made programs come with it.

- The same script checks each licence against a list of ones we allow. A git hook runs it, so
  a library under the GPL, for example, can't get in unnoticed.
- We wrote our own, rather than use `cargo-about`, because Typst's libraries also contain data
  under other terms, such as citation styles (CC BY-SA) and hyphenation patterns (some LPPL or
  MPL). Their notices aren't in the published libraries, so `licences/` has copies, and the
  check fails when a version changes.
- That data is unchanged and separate from our code, so it doesn't affect Cavy's own licence
  or people's documents. This is our reading, not legal advice.
- The file covers the site and the command together. It is longer than each needs, but simpler.

## Testing

- **Generator:** unit tests of the Typst output, plus thousands of random strings
  that must compile and come out of the document unchanged.
- **Parity:** the example CV and a letter must produce the same text as the
  original hand-written templates, and an unpacked zip must build with the `typst` CLI.
- **Compatibility:** every released schema and share codec version has a
  fixture that must keep opening.
- **Share codec:** round trips, and malformed, altered and oversized input.
- **Browser:** end-to-end checks of editing, preview, every export, import, share
  links, keyboard use and phone-sized screens, in Firefox, Chromium and WebKit. axe
  checks each screen in both themes, wide and at 320 pixels. The first engine
  download is always cut off, to test that the app retries.

## After the MVP

### Spelling and grammar

[Harper](https://writewithharper.com) does the checking. It is written in Rust, is
Apache-2.0 licensed and runs locally, so CV text still never leaves the browser.
Browsers already check spelling in the larger text boxes, for free. Harper adds some
grammar, the same results in every browser, a list of problems to work through, and the
same checks from the command line.

- **`prose.rs` in `cavy-core`** knows which parts of a document are sentences: the profile,
  text sections, bullets and the body of a letter. It leaves out anything hidden, and
  titles, names and skills, where nearly every flag would be wrong. It has no Harper in it,
  so the page can use it.
- **`spell.rs`** runs Harper, behind the `spell` feature. It isn't a crate of its own because
  each crate on crates.io needs setting up by hand. `cavy-web` must never turn it on.
- **`cavy-speller`** is that as wasm. The page fetches it only when someone chooses "Check
  spelling and grammar", in a worker of its own that ends when the dialog closes, which frees
  its memory. `worker.js` runs either module.

**Positions.** Harper reads the text without its marks (`**bold**`), so the Markdown parser
also says where each character came from. A correction is the smallest edit that makes it, and
isn't offered if it would remove a mark. `cavy check` finds the same place in the JSON file,
to report the line and to fix it without changing anything else there.

**Clear mistakes.** `--fix`, and "Fix the clear mistakes" on the site, only make changes that
are very likely right. In grammar, that is where there is one suggestion. In spelling, it is
letters swapped, a doubled letter missed or added, or the wrong capitals, with no other word as
close. "Enviroment" is reported but not fixed: a rule that fixed it would also turn an unknown
product name into the nearest word, and nobody would notice.

**Wrong flags** are the real cost. On a real CV, Harper alone flagged 24 things in the prose,
none a mistake. We skip acronyms, mixed-case words, words with digits, initials, addresses,
capitalised words in mid-sentence, prompts in letters, some fussy style rules, and a short list
of words that CVs use. That left 2, both names at the start of a bullet. The price is that it
misses a misspelt name. People can also ignore a problem until they close the document, or add a
word to their dictionary, which is `cavy.words` in the browser's storage.

| Measure | Result |
|---------|--------|
| Extra download, only when used | 6.9 MB raw, 2.5 MB gzip |
| Memory | 156 MB at first, 268 MB after a CV (measured in Node) |
| Planted mistakes found | 9 of 14 |

British English is the default, and people can choose another. It accepts `-ize` as well as
`-ise`. The version of Harper is exact, because what it finds changes between versions.

**Settings.** `cavy.toml`, in the current folder, and `cavy/config.toml` in the person's own
settings folder. There is no standard file for words to accept: each tool has its own, and this
one has room for more. Unknown names in it are errors, as they are most likely misspelt. It
only has settings for the command. What a document says and looks like belongs in the document,
or the command and the site would make different PDFs from the same file.

**Licences.** Harper's grammar rules use small language models, which can't be left out. They
were trained on text that includes GUM, parts of which allow only non-commercial use. Harper
ships the models as Apache-2.0, but hasn't answered
[a question about that](https://github.com/Automattic/harper/issues/4468). We rely on
the licence that Harper gives, and credit GUM in ours. Anyone selling a program based on Cavy should look into it.

## Address

There is no custom domain for now, so the site will be at
`craftwork4498.github.io/cavy/`. Every asset and share URL is relative, so it also
works at any other address. Moving later would break existing share links unless
the old address redirects.
