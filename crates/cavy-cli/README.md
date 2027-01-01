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

You need [Rust](https://rustup.rs) 1.97 or later.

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
| `json-resume` | A CV as [JSON Resume](https://jsonresume.org), for other tools. It has no bold, links or design |

With `-o cv.docx`, the format comes from the name.

`cavy build` also reads JSON Resume files: `cavy build resume.json`.

## Check spelling and grammar

```sh
cavy check cv.cavy.json                   # list what looks wrong
cavy check cv.cavy.json --fix             # correct the clear mistakes, and list the rest
cavy check *.cavy.json --format json      # a report for other programs
```

It works like a linter for code:

```text
cv.cavy.json:24:20: spelling: Not in the dictionary [SpellCheck] [*]
    Employment, Example Ltd, Engineer, bullet 1
    | I recieved an award
    |   ^^^^^^^^
    = change to "received" or "relieved" or "receive"

Found 1 problem in 1 file.
1 can be fixed with --fix.
```

- `[*]` marks what `--fix` would change, to the first suggestion. It changes nothing else in the
  file, but keep a copy or use version control, and read the result.
- The exit code is 0 if nothing is wrong, 1 if something is, and 2 if a file couldn't be checked.
- `--ignore` leaves out rules by the name in brackets, or everything of one kind: `spelling`,
  `grammar` or `style`.
- `--english american` expects American spelling. The default is British.
- `cavy check --fix -` reads standard input and writes the corrected file to standard output.
- It checks sentences, not titles, names, skills or anything hidden. It uses
  [Harper](https://writewithharper.com), and nothing leaves your computer.

### Settings

Put a `cavy.toml` in the folder where you run `cavy`:

```toml
[check]
words = ["Keycloak", "Wireshark"] # accept these, whatever their capitals
english = "british"               # or american, australian, canadian or indian
ignore = ["style", "RepeatedWords"]
```

For settings that you want everywhere, use the same in `~/.config/cavy/config.toml`
(`%APPDATA%\cavy\config.toml` on Windows). It follows `$XDG_CONFIG_HOME` if that is set. The lists
of both files add up. For `english`, the option on the command line wins, then `cavy.toml`.
`--config FILE` uses that file alone.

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
License for Carlito. `cavy licenses` shows them all.
