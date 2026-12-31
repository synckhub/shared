# AccessKit macOS adapter

`macos/` comes from the crates.io release `accesskit_macos` 0.26.3,
upstream [c88605b96d04431f9c3c792464a0f2f253480e94](https://github.com/AccessKit/accesskit/tree/c88605b96d04431f9c3c792464a0f2f253480e94/platforms/macos).
It is dual-licensed under Apache-2.0 and MIT. The AccessKit schema,
consumer and Windows adapter continue to use their Cargo releases.

## Why it is patched

Folio describes its documents fully in the AccessKit tree. The published
macOS adapter drops parts of that description before macOS sees it, and an
app cannot add them back. `accesskit_macos` 0.27.3 and upstream `main` still
had these gaps on 19 December 2026.

| Change | Without it | Upstream |
| --- | --- | --- |
| `setAccessibilitySelectedText:` sends `ReplaceSelectedText` to editable text | Text that another app inserts at the caret is lost | [#876](https://github.com/AccessKit/accesskit/issues/876) |
| Headings use the `AXHeading` role, with their level as the value | macOS does not recognise headings | [#830](https://github.com/AccessKit/accesskit/pull/830) |
| Tables report rows, dimensions, cell coordinates and column headers | Tables have no structure | [#830](https://github.com/AccessKit/accesskit/pull/830) |
| Tree items report and change their expanded state, report their depth, and notify on change | The file tree and PDF bookmarks have no open or closed state | [#904](https://github.com/AccessKit/accesskit/issues/904) |
| Only writable nodes offer an `AXValue` setter | PDF page text looks editable | [#900](https://github.com/AccessKit/accesskit/issues/900) |

`crates/shell/tests/macos_accessibility.rs` checks each change through the
native methods. The probes in `script/` check them in the running apps and
need macOS Accessibility permission.

## Removing it

Drop each change once the AccessKit release that GPUI uses contains it, and
the whole directory once none are left. Folio counts heading and tree levels
from 1. The upstream reports treat AccessKit levels as counted from 0, so
check the levels when moving to an upstream fix.
