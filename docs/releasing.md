# How a version is made

Each app is released alone, from its own repository, and has its own version: three numbers in the
`Cargo.toml` of its workspace.

1. Run all tests and `cargo clippy --workspace --all-targets -- -D warnings`, on macOS and Windows.
2. Write what is new in `docs/release-notes.md`, set the version, commit, and push the
   tag, such as `v1.0.1`.
3. A maintainer starts the signing. It is in a private repository, because it has the certificates of
   Synergy Inc. It builds the commit of the tag, which must be in `main`, with the scripts of
   `script/release` here, from the commit of this repository that the app names, and signs the installers and the update feeds.
4. The installers are tried on a Mac and on Windows, and then released in the repository of the app. From that moment
   installed copies update.

| Download | For |
|---|---|
| `SynckHub-Folio-<version>-apple-silicon.dmg` | Macs with Apple silicon, macOS 12 or newer |
| `SynckHub-Folio-<version>-intel-mac.dmg` | Macs with an Intel processor |
| `SynckHub-Folio-<version>-windows-setup.exe` | Windows 10 (1809) or newer, 64-bit |

Those of the PDF editor start with `SynckHub-PDF`.

## Trying the packaging

From the folder of an app. It works without the certificates, with any Ed25519 public key in `APP_UPDATE_PUBLIC_KEY`:

```sh
script/shared release/fetch-sparkle target/sparkle
script/shared release/macos.py arm64 target/sparkle target/dist --ad-hoc
```

On Windows, `python script/shared release/windows.ps1 -Destination target/dist -Unsigned`. An installed
Windows build reads a test feed when `APP_UPDATE_FEED` names one on `http://localhost`.
