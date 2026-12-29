# Cavy

Make a good-looking CV in your browser: fill in a form, watch the CV update as
you type, and download the PDF. No account, and your data stays on your device.

A cavy is a guinea pig, and there is a CV hidden in the name.

> **Status: test version.** Try it at <https://craftwork4498.github.io/cavy/>.
> Saved files and share links may stop working until the first release. See the
> [backlog](docs/backlog.md) for progress.

## What it does

- **Live preview.** [Typst](https://typst.app) runs in the browser, so the
  preview is the same document as the PDF.
- **Several CVs.** Tailor one to each job. They share your name and contact
  details, unless you give one its own.
- **Save and reopen.** Save a CV as a file, or back up everything at once.
- **Share with a link.** The CV is stored in the link itself, not on a server.
  Anyone who has the link can read it.
- **Take the source.** Download a zip of Typst files to edit on typst.app or
  build on your own computer.

Cover letters, and spelling and grammar checking, are planned after the first
release.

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

[MIT](LICENSE). The CVs you make are yours, with no credit needed.
