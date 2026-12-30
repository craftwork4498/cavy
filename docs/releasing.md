# Releasing

A release publishes the `cavy` command and deploys the site, from the same commit. So the
command can always open what the site saves. Pushing to `main` only runs the tests. Even a small
fix to the site needs a release, so make one whenever it is worth having: `v0.2.1` costs nothing.

Three crates are published to crates.io, always together and at the same version:
`cavy-core`, `cavy-render` and `cavy`. They depend on each other at exactly that version. The
web crates have `publish = false`.

**A published version is permanent.** It can be withdrawn with `cargo yank`, but never deleted
or replaced. Fix a broken release by making another.

## Making a release

Do the [one-time setup](#one-time-setup) first. Then:

```sh
mise run tag v0.2.0
```

Before 1.0, raise the middle number if a command or option changes in a way that could break
a script. The task:

1. Checks that you are on `main` with nothing uncommitted, not behind GitHub, and that the
   tag is new.
2. Sets the version in `Cargo.toml` and `Cargo.lock`, and commits "Release v0.2.0". If that is
   already the version, it tags the current commit instead.
3. Runs the hooks, the tests and `mise run release:check`, which packages the crates as
   crates.io would.
4. Makes the tag, asks you to confirm, and pushes `main` and the tag together.

If a check fails, fix it, commit and run the task again. `--no-push` stops after tagging, and
`--yes` skips the question.

The Release workflow (`.github/workflows/release.yml`) then:

1. Repeats the checks, and makes sure the tag matches the version. It also builds the site and
   tests it in Firefox, Chromium and WebKit (`site.yml`). If anything fails, it stops here,
   before the parts that can't be undone.
2. Publishes the crates in order. It skips any that are already there, so it can be run
   again after a failure.
3. Deploys the site that it tested, and creates a GitHub release with notes.
4. Builds `cavy` for Linux and macOS (Intel and ARM) and Windows (Intel), and attaches them
   with their checksums (`binaries.yml`).

Each program is attached as soon as it is built. GitHub sometimes has no macOS runner free, and
the run then ends as failed, but everything else is already released. Choose **Re-run failed
jobs** later to add the missing ones.

To try those builds without a release, run the **Binaries** workflow by hand from the Actions
tab. It keeps them with the run.

To go back to an earlier site, or deploy one again, run the **Pages** workflow by hand and give
the tag. It tests it again first. Files saved by a newer version may not open in an older one.

None of these use a build cache, because they make what people download.

If the browser tests fail on a tag, nothing is published. Delete the tag (`git push origin
:v0.2.0` and `git tag -d v0.2.0`), fix the problem and run the task again with the same version.

If a change needs a newer Rust, raise `rust-version` in `Cargo.toml` and in both READMEs. CI
checks it with `mise run lint:msrv`.

## One-time setup

GitHub proves to crates.io which workflow is running, and gets a short-lived token. This is
[trusted publishing](https://crates.io/docs/trusted-publishing), and means no token is stored in
GitHub. It only works for crates that exist, so the first release is by hand:

1. Sign in to <https://crates.io> with GitHub, and confirm an email address.
2. Make a token at <https://crates.io/settings/tokens> with the scopes `publish-new` and
   `publish-update`, and run `cargo login`.
3. On an up-to-date `main`, run `mise run release:check`, then:

   ```sh
   cargo publish -p cavy-core -p cavy-render -p cavy
   ```

4. For each of the three crates on crates.io, open **Settings**, then **Trusted Publishing**,
   and add a GitHub publisher: owner `craftwork4498`, repository `cavy`, workflow
   `release.yml`, environment `release`.
5. In the GitHub repository, under **Settings**, then **Environments**, create one named
   `release`. Add yourself as a required reviewer to approve each publish.
6. Under **Environments**, open `github-pages`, and allow tags matching `v*` as well as the branch
   `main`. Without it, a release can't deploy the site.
7. Run `mise run tag v0.1.0`. The workflow sees that the crates are published, and only makes the
   GitHub release.
8. Delete the token from step 2.
9. In the main README, change the install command to `cargo install cavy --locked`, and link to
   the ready-made programs.
