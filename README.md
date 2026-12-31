# What the apps of SynckHub share

[SynckHub Folio](https://github.com/synckhub/folio), the free office suite, and
[SynckHub PDF](https://github.com/synckhub/pdf), the free PDF editor, are built with this. It is not an app.

| Path | What it is |
|---|---|
| `crates/shell` | The frontend: design tokens, localisation runtime, widgets, title bar, printing, history, updates |
| `crates/agent` | What runs Claude and ChatGPT, without an interface |
| `crates/dictation` | Speech to text on the computer itself |
| `crates/publish` | How a file is saved without ever leaving half of it |
| `crates/fetch`, `languages`, `windows-resources` | Downloads, the languages of the person, and the icon of an app on Windows |
| `vendor` | Code from other projects that we changed |
| `assets` | Icons, and the font of the interface |
| `script` | What makes, signs and packs an app |
| `stats` | What receives the statistics of the apps |

[How the apps use it](docs/building.md). [Their look](docs/design-system.md).
[How a version of one is made](docs/releasing.md).

## Questions, faults and changes

What does not work in an app, or what you miss, goes to the issues of
[Folio](https://github.com/synckhub/folio/issues) or [SynckHub PDF](https://github.com/synckhub/pdf/issues). A
security problem goes to [a private report](https://github.com/synckhub/shared/security/advisories/new)
instead.

All work on it is done here, and pull requests are welcome. [AGENTS.md](AGENTS.md) says how we
work, for people and for agents. For something large, open an issue first. What you send is under the
licence below.

## Authors and licence

Created by Jaime Rivas, it belongs to Synergy Inc. It is under the
[Apache License 2.0](LICENSE): anyone may use, change and share it, also in a closed
product, if the licence and the [copyright notice](NOTICE) stay with it. Code from other projects in `vendor/`
and the font in `assets/fonts/` keep their own licences.
