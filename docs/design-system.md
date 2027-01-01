# The look of Folio and SynckHub PDF

The sizes of the interface are in [`metrics.rs`](../crates/shell/src/metrics.rs) of the shell, and only
there. Both apps use them for everything they show. A new role gets a name there first; code of the
interface uses the names, never numbers.

Interface sizes are in logical px. Document sizes are in pt and are not about this, except where the
page meets the interface.

## Principles

1. **Fixed px on a grid of 4.** Spacing is 4, 8, 12, 16, 24 or 32: `S4` to `S32`. 2, 3 and 6 are only
   for gaps inside a control, such as an icon beside its label.
2. **No rem sizes.** The component library makes 1 rem the size of the interface text, so its `p_2()`,
   `gap_1()`, `h_8()`, `rounded_md()` and `text_sm()` give sizes that are off the grid.
3. **The interface size changes text, rows and controls together,** never the padding. Compact,
   Standard and Large are text of 12, 13 and 14 and rows and controls of 24, 28 and 32.
4. **One height for each role.** Every row, button, input and list of choices in one place has the
   same height. A control that becomes an input while one edits keeps its height.
5. **One size of icon for each place:** `ICON` in rows and controls, `RAIL_ICON` at the edges of the
   window, `SMALL_ICON` for arrows and crosses.
6. **What two apps show lives in the shell,** with the same names and places in both.
7. **Every control of the ribbon and every item of its menus has letters after Alt,** those of Microsoft
   where it has the command.

## Which name for what

| What | Name |
| --- | --- |
| Rows, inputs, menus, settings | `text()` |
| Tabs, ribbon, buttons, status bar, notes | `text_small()` |
| Hints and small signs | `text_caption()` |
| Title of a panel or a dialog | `text()`, semibold |
| Title of a page | `text_title()`, semibold |
| Row of a list or a tree, and of two lines | `row()`, `row_double()` |
| Button, input, list of choices | `control()` |
| Button in a bar, and in the status bar | `control_small()`, `control_mini()` |
| Title bar, header of a panel, status bar | `BAR`, `PANEL_HEADER`, `STATUS_BAR` |
| Icons at the edges of the window | `RAIL`, `RAIL_BUTTON`, `RAIL_ICON` |
| Inset of a row, and of each level in a tree | `ROW_INSET`, `INDENT` |
| Sides of a panel | `PANEL_PAD` |
| Row in settings and properties | `FORM_ROW`, `FORM_LABEL` |
| Corners of controls, of menus and tooltips, of cards, pages and dialogs | `RADIUS`, `RADIUS_POPOVER`, `RADIUS_CARD` |
| The bar to dictate with, over the end of a text | `shell::dictation::bar`, `control_small()`, `S8` above the edge, with `DICTATION_GRIP` to drag it by, which shows the sound |
| Dialogs | `DIALOG_PAD`, `DIALOG_GAP`, and `DIALOG_S`, `DIALOG_M` or `DIALOG_L` wide |

Tables in a document have the measures of the document, the same on the screen and in print
(`crates/folio-format/src/table.rs` of Folio).
