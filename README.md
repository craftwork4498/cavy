# Cavy

Make a good-looking CV and cover letter in your browser: fill in a form, watch
the page update as you type, and download the PDF. No account, and your data stays on your device.

A cavy is a guinea pig, and there is a CV hidden in the name.

> **Status: test version.** Try it at <https://craftwork4498.github.io/cavy/>.
> Files and links you make now will keep working. See the
> [backlog](docs/backlog.md) for progress.

## What it does

- **Live preview.** [Typst](https://typst.app) runs in the browser, so the
  preview is the same document as the PDF. Click any part of it to edit that part.
- **Several CVs.** Tailor one to each job. They share your name and contact
  details, unless you give one its own, and you can copy jobs or sections between them.
  Linked jobs stay the same in each, while you choose which bullets to show.
- **Cover letters.** They match your CV and start with prompts to replace. Cavy
  tells you if any are left.
- **Your choice of design.** Three layouts, two fonts, and the text size, margins and colour.
- **Works offline**, after your first visit.
- **Save and reopen.** Save a document as a file, or back up everything at once.
- **Share a CV with a link.** It is stored in the link itself, not on a server.
  Anyone who has the link can read it, unless you protect it with a password.
- **Word, if they insist.** Download an editable `.docx` with a simpler layout.
- **Spelling and grammar.** Checked in your browser, when you ask. There are hints on writing too.
- **Move to or from other tools.** Opens and saves CVs in [JSON Resume](https://jsonresume.org).
- **Take the source.** Download a zip of Typst files to edit on typst.app or
  build on your own computer.

## Command line

`cavy` builds the same documents on your own computer, for scripts or for keeping a CV in
git. Save one from the site with **File**, then **Save as a Cavy file**, and:

```sh
cavy build cv.cavy.json                      # cv.pdf, beside it
cavy build cv.cavy.json -f pdf,docx          # a Word file too
cavy build *.cavy.json -f pdf,docx -o out/   # several, into a folder
cavy check cv.cavy.json --fix                # correct clear spelling and grammar mistakes
```

To install it, you need [Rust](https://rustup.rs) 1.97 or later.

```sh
cargo install --locked cavy
cargo binstall cavy  # or if you use cargo-binstall
```

It takes a few minutes, because it compiles Typst. The
[command's own README](crates/cavy-cli/README.md) has the other options.

## Development

The site is static and written in Rust with [Leptos](https://leptos.dev), to be
hosted on GitHub Pages. You need [mise](https://mise.jdx.dev/getting-started.html),
which installs everything else:

```sh
mise trust
mise install
mise run setup    # install the git hooks
mise run web      # serve the app at http://localhost:8080
mise run check    # run the checks and tests
```

The first build takes several minutes, because it compiles Typst.

Run `mise tasks` to list the other commands.

- [docs/design.md](docs/design.md): how it works, and why
- [docs/backlog.md](docs/backlog.md): what is done and what is next
- [AGENTS.md](AGENTS.md): conventions for contributors and coding agents

## Licence

[MIT](LICENSE). The CVs and letters you make are yours, with no credit needed.
The fonts and libraries it includes have their own licences, listed in
[THIRD-PARTY-LICENSES.txt](crates/cavy-cli/THIRD-PARTY-LICENSES.txt).
