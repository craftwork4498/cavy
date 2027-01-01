# Your document

Made with Cavy. This folder is a complete [Typst](https://typst.app) project, so
you can keep editing your CV or cover letter without Cavy.

| File | What it is |
|------|------------|
| `main.typ` | Your name and contact details. For a CV, also your profile and the order of sections. For a letter, all of its text |
| `content/*.typ` | The text of each section (CVs only) |
| `cv.typ` | The design: spacing, headings and fonts. The layout, font, sizes and colour are options, which you can set in `main.typ` |
| `letter.typ` | The layout of a letter (letters only) |
| `fonts/` | The fonts used, with their licences |
| `data.cavy.json` | Your document as data, including anything you hid. Open this in Cavy to edit it there again |
| `mise.toml` | Typst version and build commands, for local use only |

Changes you make to the Typst files can't be loaded back into Cavy.

## Edit online with typst.app

1. Sign in at [typst.app](https://typst.app) and create an empty project.
2. Upload all the `.typ` files, and the `content` and `fonts` folders. Replace the
   project's own `main.typ` with this one.
3. For a CV, check that the section files are still in a folder called `content`. If not,
   create it and move them in. The fonts work from any folder.
4. Open `main.typ` to see your document, then export it as a PDF.

If you get errors about the code, check the project's settings and choose Typst
0.13 or newer.

## Build on your own computer

With [mise](https://mise.jdx.dev/getting-started.html), which installs the right
version of Typst:

```sh
mise trust
mise install
mise run build
```

Or [install Typst](https://github.com/typst/typst#installation) and run:

```sh
typst compile --font-path fonts main.typ
```

## Licence

The design is under the MIT License (see `LICENSE`). What you write is yours, and doesn't
need to include the licence or any credit. The fonts are under the SIL Open Font
License (see the `OFL` files in `fonts/`).
