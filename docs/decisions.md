# Decisions

What was decided about what the apps of SynckHub share, and why, newest last. A later decision that changes an
earlier one says so. Those before 1.0.0 are in the design system and the code itself.

## 1 · The work is done in public (28 Dec 2026)

- **This repository is the only one where it is developed.** Every change is made here, faults and wishes are its issues, and a change from
  anybody comes in by a pull request.
- **Only the signing is elsewhere,** in a private repository without any code of the apps, since it has the
  certificates of Synergy Inc. and the computers that build. It builds a tag of an app. This one has no secret and no computer of ours, so a
  pull request can never reach them.

## 2 · Each app has its own repository (31 Dec 2026)

- **Folio, SynckHub PDF and each new app have a repository of their own,** and what two of them need is in
  [synckhub/shared](https://github.com/synckhub/shared). Each app has its own version and is released alone.
- **An app takes one commit of `shared`,** which its `Cargo.toml` names. A change there is finished when Folio and
  SynckHub PDF both use it, the same day, so that the apps stay alike.

## 3 · Every control of the ribbon has letters (1 Jan 2027)

- **Alt shows the letters, as in Office: first those of the tabs, then those of the controls and of their menus.**
  On a Mac it is Option, pressed and let go alone, so that with another key it still types special characters.
  Who knows the letters types them without waiting. Esc goes back a step, and a click ends it.
- **They are the letters of Microsoft wherever it has the command,** since people have them in their fingers, also
  where the command is in another tab than ours. What only we have takes letters that are free.
- **Each app keeps its table of letters,** and a test says that no two things share them and that nothing in the
  ribbon is without. `ribbon_keys.rs` of the shell does all the rest.
