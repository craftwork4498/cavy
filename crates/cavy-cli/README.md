# cavy

Build CVs and cover letters from [Cavy](https://craftwork4498.github.io/cavy/) files,
on your own computer.

Make your CV on the site, which works in the browser and needs no account. Choose
**File**, then **Save as a Cavy file**. Then:

```sh
cavy build cv.cavy.json                      # cv.pdf, beside it
cavy build cv.cavy.json -f pdf,docx          # a Word file too
cavy build cv.cavy.json -o Sam-Taylor-CV.pdf # choose the name
cavy build *.cavy.json -f pdf,docx -o out/   # several, into a folder
```

The PDF is the one the site makes. [Typst](https://typst.app) and the fonts are built in, so
there is nothing else to install, and it works offline.

## Install

You need [Rust](https://rustup.rs) 1.92 or later.

```sh
cargo install cavy --locked
```

It takes a few minutes, because it compiles Typst.

## Formats

| `--format` | What you get |
|------------|--------------|
| `pdf` | The finished document. This is the default |
| `docx` | An editable Word file, with a simpler layout |
| `zip` | A Typst project with the fonts, to edit on typst.app or build yourself |

With `-o cv.docx`, the format comes from the name.

## Good to know

- Existing files are replaced, as with other build tools.
- A letter without a date gets today's. Use `--date "4 January 2027"` to choose one, for
  example to get the same file every time.
- If a letter still has prompts to fill in, such as `[where you saw it]`, it is built with a
  warning.
- `-` reads from standard input, or writes to standard output:
  `cavy build - -o - < cv.cavy.json > cv.pdf`
- If any file fails, the others are still built, and the exit code is 1.
- Backups hold several documents, so save the one you want as a Cavy file instead.

## Licence

MIT. The fonts and libraries inside have their own licences, such as the SIL Open Font
License for Noto Sans. `cavy licenses` shows them all.
