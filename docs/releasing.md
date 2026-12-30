# Releasing the command

The site deploys itself from `main`. This is only about the `cavy` command on crates.io.

Three crates are published together: `cavy-core`, `cavy-render` and `cavy`. The web crates have
`publish = false`.

**A published version is permanent.** It can be withdrawn with `cargo yank`, but never deleted
or replaced, and the names stay taken.

## The first time

1. Sign in to <https://crates.io> with GitHub, and confirm an email address under Account
   settings.
2. Make a token under API Tokens, with the scopes `publish-new` and `publish-update`.
3. Run `cargo login` and paste it. Never commit it.

## Each release

1. Choose the version. Before 1.0, raise the middle number if a command or option changes in a
   way that could break a script.
2. In the root `Cargo.toml`, change `version` under `[workspace.package]` and the two versions
   beside the paths under `[workspace.dependencies]`. Run `cargo check` to update `Cargo.lock`.
3. Commit it, and make sure CI passes on `main`.
4. Check the packages. This uploads nothing:

   ```sh
   mise run publish:check
   ```

5. Publish. Cargo puts them in the right order and waits for each:

   ```sh
   cargo publish -p cavy-core -p cavy-render -p cavy
   ```

6. Tag it: `git tag v0.1.0 && git push origin v0.1.0`.
7. Try it: `cargo install cavy --locked`, then `cavy --version`.

After the first release, change the install command in the main README to
`cargo install cavy --locked`, and tick off the backlog.
