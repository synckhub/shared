# How the apps use this code

## An app takes one commit

The `Cargo.toml` of an app's workspace names one commit of this repository for everything it takes from
here, crates and what is in `vendor`:

```toml
[workspace.dependencies]
shell = { git = "https://github.com/synckhub/shared", rev = "…" }

[patch.crates-io]
accesskit_macos = { git = "https://github.com/synckhub/shared", rev = "…" }
gpui-fast = { git = "https://github.com/synckhub/shared", rev = "…" }
gpui_platform_windows = { git = "https://github.com/synckhub/shared", rev = "…" }
```

An app that reads or draws PDFs also needs the patches for `vendor/craft-libs` and
`vendor/pdfcraft`, as in the `Cargo.toml` of Folio. Nothing here compiles those two: the tests that
use them are those of the apps.

## Changing something

1. Have this repository beside those of the apps, in one folder.
2. Try it in an app, from the app's folder, without a commit:

   ```sh
   cargo run --config ../shared/.cargo/local.toml
   script/shared --local install-macos
   ```

   Cargo then leaves the shared code out of the app's `Cargo.lock`. The last step puts it back, and so does
   `git checkout Cargo.lock`. A change of something in `vendor` is not seen this way.
3. Commit and push here.
4. In the folder of Folio and in that of SynckHub PDF, the same day, run `../shared/script/pin`. It writes the
   last commit of this repository in the app's `Cargo.toml` and `Cargo.lock`. Test the app, commit and push.

## The scripts

They work on the app in whose folder they run. An app runs them with its `script/shared`, which takes them
from the commit that the app names. What they need to know of it is in its folder `apps/<app>`: `app.json`
has its names, its identifier, where its releases are, the command it brings and the licences that Cargo
does not know of. `Info.plist` and `setup.iss` say what it opens on a Mac and on Windows.

## A new app

It needs a repository with `apps/<app>` and those three files, its icons, `script/shared` copied from another
app, `.cargo/config.toml`, and the names of its crates and patches as above.
