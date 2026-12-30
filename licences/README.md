# Licences of what we include

`mise run licences` writes `crates/cavy-cli/THIRD-PARTY-LICENSES.txt`: the licences of everything
inside the site and the `cavy` command. The site shows it at `licences.html`, `cavy licenses`
prints it, and it goes in the ready-made programs. Don't edit it by hand.

Most of it comes from the libraries themselves. This folder holds what they leave out, copied
unchanged from each project (`rust.txt` is a summary):

- `index.json`, under `crates` and `repositories`: licence files for libraries that don't include
  one. `"MIT"` means that the project doesn't have one anywhere, so the standard text is used
  with the authors it names.
- `index.json`, under `extras`: data and code that isn't a Rust library, such as fonts.
- `Apache-2.0.txt`: for libraries under that licence that don't include it.

## When the check fails

`mise run licences:check` runs as a git hook and in CI.

- **Out of date**: run `mise run licences`, and commit the result.
- **A licence that isn't allowed**: a library has terms we haven't looked at. Read them. If they
  let us ship it in an MIT program, add the licence to `ALLOWED` in `scripts/licences.mjs`. If
  not, don't use the library.
- **No licence file**: find it in the project's repository, and add it to `index.json`.
- **A version has changed**: a library in `extras` was updated. Get the notices for the new
  version from its repository, then change the version in `index.json`.

The check can't see data that a library includes but doesn't mention. Look for it when adding
a large library.
