# Your CV

Made with Cavy. This folder is a complete [Typst](https://typst.app) project, so
you can keep editing your CV without Cavy.

| File | What it is |
|------|------------|
| `main.typ` | Your name, contact details, profile and the order of sections |
| `content/*.typ` | The text of each section |
| `cv.typ` | The design: spacing, headings and fonts |
| `fonts/` | Noto Sans, the font used, with its licence |
| `cv.cavy.json` | Your CV as data, including anything you hid. Open this in Cavy to edit it there again |
| `mise.toml` | Typst version and build commands, for local use only |

Changes you make to the Typst files can't be loaded back into Cavy.

## Edit online with typst.app

1. Sign in at [typst.app](https://typst.app) and create an empty project.
2. Upload `main.typ`, `cv.typ`, and the `content` and `fonts` folders. Replace the
   project's own `main.typ` with this one.
3. Check that the section files are still in a folder called `content`. If not,
   create it and move them in. The fonts work from any folder.
4. Open `main.typ` to see your CV, then export it as a PDF.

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
typst compile --font-path fonts main.typ CV.pdf
```

## Licence

The design is under the MIT License (see `LICENSE`). Your CV is yours, and doesn't
need to include the licence or any credit. Noto Sans is under the SIL Open Font
License (see `fonts/OFL.txt`).
