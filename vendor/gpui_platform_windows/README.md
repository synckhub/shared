# GPUI for Windows

The crates.io release `gpui_platform_windows` 0.3.0, from
[zed-industries/gpui 531fd5df](https://github.com/zed-industries/gpui/tree/531fd5df),
under Apache-2.0, with one change from upstream that no release has yet:

- [#429](https://github.com/zed-industries/gpui/pull/429) (aadb652f): a line
  that starts in Arabic or Hebrew is laid out from right to left. Without it
  its words stand in the wrong order where it also has Latin ones.

Delete this folder, its line in `[patch.crates-io]` and the one in `exclude`
when Folio moves to a GPUI release that has it.
