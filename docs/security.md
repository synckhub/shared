# What keeps the apps safe

## Updates

An installed release replaces itself only with a file signed by our own
Ed25519 key. The key is not on the server that offers the file, so whoever
controls the download cannot make the app run something else. An older version is
never offered. The feed can be read from another place only on this computer, and
its file still needs the signature.
[Shared part](../crates/shell/src/updates.rs) ·
[macOS](../crates/shell/src/updates/macos.rs) ·
[Windows](../crates/shell/src/updates/windows.rs)

## Assistants

`crates/agent` runs the programs of Claude and ChatGPT that are on the computer, with the person's own
account. What an app gives one is in a temporary folder.
[Programs and their limits](../crates/agent/src/lib.rs)
