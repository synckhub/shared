# Fluent UI System Icons

The upstream is [microsoft/fluentui-system-icons](https://github.com/microsoft/fluentui-system-icons)
at `2e4da95009de778ae0f41ec6c17bc67c97f4dc56`, MIT (see `LICENSE`). SynckHub
pins the same revision.

`icons/` holds unmodified copies of these upstream SVGs, under the
`assets/<Name>/SVG/` path:

| File | Upstream |
| --- | --- |
| `book_open_20_color.svg` | `Book Open/SVG/ic_fluent_book_open_20_color.svg` |
| `document_folder_20_color.svg` | `Document Folder/SVG/ic_fluent_document_folder_20_color.svg` |
| `document_20_color.svg` | `Document/SVG/ic_fluent_document_20_color.svg` |
| `image_20_color.svg` | `Image/SVG/ic_fluent_image_20_color.svg` |
| `table_20_color.svg` | `Table/SVG/ic_fluent_table_20_color.svg` |

`regular/` holds Regular (outline) icons. Their only modification is replacing
`fill="#212121"` with `fill="currentColor"` for Folio's command tinting.
The Chat Sparkle geometry comes from the same revision’s published
`@fluentui/react-icons` 2.0.341 package.
The 20-pixel SVGs are used where the upstream has no 16-pixel Regular SVG, and
for Panel Left and Panel Right, which are drawn at that size; the geometry of
these two and of Text Proofing Tools comes from `@fluentui/react-icons` 2.0.331.

| File | Upstream (relative to `assets/`) |
| --- | --- |
| `ic_fluent_add_16_regular.svg` | `Add/SVG/ic_fluent_add_16_regular.svg` |
| `ic_fluent_align_bottom_16_regular.svg` | `Align Bottom/SVG/ic_fluent_align_bottom_16_regular.svg` |
| `ic_fluent_align_center_vertical_16_regular.svg` | `Align Center Vertical/SVG/ic_fluent_align_center_vertical_16_regular.svg` |
| `ic_fluent_align_top_16_regular.svg` | `Align Top/SVG/ic_fluent_align_top_16_regular.svg` |
| `ic_fluent_arrow_counterclockwise_16_regular.svg` | `Arrow Counterclockwise/SVG/ic_fluent_arrow_counterclockwise_16_regular.svg` |
| `ic_fluent_arrow_down_16_regular.svg` | `Arrow Down/SVG/ic_fluent_arrow_down_16_regular.svg` |
| `ic_fluent_arrow_export_16_regular.svg` | `Arrow Export/SVG/ic_fluent_arrow_export_16_regular.svg` |
| `ic_fluent_arrow_fit_16_regular.svg` | `Arrow Fit/SVG/ic_fluent_arrow_fit_16_regular.svg` |
| `ic_fluent_arrow_import_16_regular.svg` | `Arrow Import/SVG/ic_fluent_arrow_import_16_regular.svg` |
| `ic_fluent_arrow_left_16_regular.svg` | `Arrow Left/SVG/ic_fluent_arrow_left_16_regular.svg` |
| `ic_fluent_arrow_redo_16_regular.svg` | `Arrow Redo/SVG/ic_fluent_arrow_redo_16_regular.svg` |
| `ic_fluent_arrow_repeat_all_16_regular.svg` | `Arrow Repeat All/SVG/ic_fluent_arrow_repeat_all_16_regular.svg` |
| `ic_fluent_arrow_right_16_regular.svg` | `Arrow Right/SVG/ic_fluent_arrow_right_16_regular.svg` |
| `ic_fluent_arrow_swap_16_regular.svg` | `Arrow Swap/SVG/ic_fluent_arrow_swap_16_regular.svg` |
| `ic_fluent_arrow_undo_16_regular.svg` | `Arrow Undo/SVG/ic_fluent_arrow_undo_16_regular.svg` |
| `ic_fluent_arrow_up_16_regular.svg` | `Arrow Up/SVG/ic_fluent_arrow_up_16_regular.svg` |
| `ic_fluent_border_all_16_regular.svg` | `Border All/SVG/ic_fluent_border_all_16_regular.svg` |
| `ic_fluent_border_bottom_20_regular.svg` | `Border Bottom/SVG/ic_fluent_border_bottom_20_regular.svg` |
| `ic_fluent_border_left_20_regular.svg` | `Border Left/SVG/ic_fluent_border_left_20_regular.svg` |
| `ic_fluent_border_none_16_regular.svg` | `Border None/SVG/ic_fluent_border_none_16_regular.svg` |
| `ic_fluent_border_outside_20_regular.svg` | `Border Outside/SVG/ic_fluent_border_outside_20_regular.svg` |
| `ic_fluent_border_right_20_regular.svg` | `Border Right/SVG/ic_fluent_border_right_20_regular.svg` |
| `ic_fluent_border_top_20_regular.svg` | `Border Top/SVG/ic_fluent_border_top_20_regular.svg` |
| `ic_fluent_border_top_bottom_double_20_regular.svg` | `Border Top Bottom Double/SVG/ic_fluent_border_top_bottom_double_20_regular.svg` |
| `ic_fluent_calculator_16_regular.svg` | `Calculator/SVG/ic_fluent_calculator_16_regular.svg` |
| `ic_fluent_calendar_16_regular.svg` | `Calendar/SVG/ic_fluent_calendar_16_regular.svg` |
| `ic_fluent_chat_sparkle_16_regular.svg` | `Chat Sparkle/SVG/ic_fluent_chat_sparkle_16_regular.svg` |
| `ic_fluent_checkmark_16_regular.svg` | `Checkmark/SVG/ic_fluent_checkmark_16_regular.svg` |
| `ic_fluent_checkmark_circle_16_regular.svg` | `Checkmark Circle/SVG/ic_fluent_checkmark_circle_16_regular.svg` |
| `ic_fluent_chevron_down_16_regular.svg` | `Chevron Down/SVG/ic_fluent_chevron_down_16_regular.svg` |
| `ic_fluent_chevron_left_16_regular.svg` | `Chevron Left/SVG/ic_fluent_chevron_left_16_regular.svg` |
| `ic_fluent_chevron_right_16_regular.svg` | `Chevron Right/SVG/ic_fluent_chevron_right_16_regular.svg` |
| `ic_fluent_chevron_up_16_regular.svg` | `Chevron Up/SVG/ic_fluent_chevron_up_16_regular.svg` |
| `ic_fluent_clipboard_paste_16_regular.svg` | `Clipboard Paste/SVG/ic_fluent_clipboard_paste_16_regular.svg` |
| `ic_fluent_clock_16_regular.svg` | `Clock/SVG/ic_fluent_clock_16_regular.svg` |
| `ic_fluent_code_16_regular.svg` | `Code/SVG/ic_fluent_code_16_regular.svg` |
| `ic_fluent_comment_16_regular.svg` | `Comment/SVG/ic_fluent_comment_16_regular.svg` |
| `ic_fluent_copy_16_regular.svg` | `Copy/SVG/ic_fluent_copy_16_regular.svg` |
| `ic_fluent_cut_16_regular.svg` | `Cut/SVG/ic_fluent_cut_16_regular.svg` |
| `ic_fluent_data_bar_vertical_16_regular.svg` | `Data Bar Vertical/SVG/ic_fluent_data_bar_vertical_16_regular.svg` |
| `ic_fluent_database_16_regular.svg` | `Database/SVG/ic_fluent_database_16_regular.svg` |
| `ic_fluent_decimal_arrow_left_20_regular.svg` | `Decimal Arrow Left/SVG/ic_fluent_decimal_arrow_left_20_regular.svg` |
| `ic_fluent_decimal_arrow_right_20_regular.svg` | `Decimal Arrow Right/SVG/ic_fluent_decimal_arrow_right_20_regular.svg` |
| `ic_fluent_delete_16_regular.svg` | `Delete/SVG/ic_fluent_delete_16_regular.svg` |
| `ic_fluent_dismiss_16_regular.svg` | `Dismiss/SVG/ic_fluent_dismiss_16_regular.svg` |
| `ic_fluent_dismiss_circle_16_regular.svg` | `Dismiss Circle/SVG/ic_fluent_dismiss_circle_16_regular.svg` |
| `ic_fluent_document_16_regular.svg` | `Document/SVG/ic_fluent_document_16_regular.svg` |
| `ic_fluent_document_add_16_regular.svg` | `Document Add/SVG/ic_fluent_document_add_16_regular.svg` |
| `ic_fluent_document_arrow_left_16_regular.svg` | `Document Arrow Left/SVG/ic_fluent_document_arrow_left_16_regular.svg` |
| `ic_fluent_document_edit_16_regular.svg` | `Document Edit/SVG/ic_fluent_document_edit_16_regular.svg` |
| `ic_fluent_document_margins_20_regular.svg` | `Document Margins/SVG/ic_fluent_document_margins_20_regular.svg` |
| `ic_fluent_document_multiple_16_regular.svg` | `Document Multiple/SVG/ic_fluent_document_multiple_16_regular.svg` |
| `ic_fluent_document_page_break_20_regular.svg` | `Document Page Break/SVG/ic_fluent_document_page_break_20_regular.svg` |
| `ic_fluent_document_pdf_16_regular.svg` | `Document PDF/SVG/ic_fluent_document_pdf_16_regular.svg` |
| `ic_fluent_document_settings_16_regular.svg` | `Document Settings/SVG/ic_fluent_document_settings_16_regular.svg` |
| `ic_fluent_document_table_16_regular.svg` | `Document Table/SVG/ic_fluent_document_table_16_regular.svg` |
| `ic_fluent_document_text_16_regular.svg` | `Document Text/SVG/ic_fluent_document_text_16_regular.svg` |
| `ic_fluent_document_word_16_regular.svg` | `Document Word/SVG/ic_fluent_document_word_16_regular.svg` |
| `ic_fluent_edit_16_regular.svg` | `Edit/SVG/ic_fluent_edit_16_regular.svg` |
| `ic_fluent_eye_16_regular.svg` | `Eye/SVG/ic_fluent_eye_16_regular.svg` |
| `ic_fluent_eye_off_16_regular.svg` | `Eye Off/SVG/ic_fluent_eye_off_16_regular.svg` |
| `ic_fluent_filter_16_regular.svg` | `Filter/SVG/ic_fluent_filter_16_regular.svg` |
| `ic_fluent_filter_dismiss_16_regular.svg` | `Filter Dismiss/SVG/ic_fluent_filter_dismiss_16_regular.svg` |
| `ic_fluent_flow_16_regular.svg` | `Flow/SVG/ic_fluent_flow_16_regular.svg` |
| `ic_fluent_folder_16_regular.svg` | `Folder/SVG/ic_fluent_folder_16_regular.svg` |
| `ic_fluent_folder_add_16_regular.svg` | `Folder Add/SVG/ic_fluent_folder_add_16_regular.svg` |
| `ic_fluent_folder_open_16_regular.svg` | `Folder Open/SVG/ic_fluent_folder_open_16_regular.svg` |
| `ic_fluent_font_decrease_20_regular.svg` | `Font Decrease/SVG/ic_fluent_font_decrease_20_regular.svg` |
| `ic_fluent_font_increase_20_regular.svg` | `Font Increase/SVG/ic_fluent_font_increase_20_regular.svg` |
| `ic_fluent_grid_16_regular.svg` | `Grid/SVG/ic_fluent_grid_16_regular.svg` |
| `ic_fluent_group_20_regular.svg` | `Group/SVG/ic_fluent_group_20_regular.svg` |
| `ic_fluent_highlight_16_regular.svg` | `Highlight/SVG/ic_fluent_highlight_16_regular.svg` |
| `ic_fluent_history_16_regular.svg` | `History/SVG/ic_fluent_history_16_regular.svg` |
| `ic_fluent_image_16_regular.svg` | `Image/SVG/ic_fluent_image_16_regular.svg` |
| `ic_fluent_image_alt_text_16_regular.svg` | `Image Alt Text/SVG/ic_fluent_image_alt_text_16_regular.svg` |
| `ic_fluent_line_horizontal_1_16_regular.svg` | `Line Horizontal 1/SVG/ic_fluent_line_horizontal_1_16_regular.svg` |
| `ic_fluent_line_horizontal_3_16_regular.svg` | `Line Horizontal 3/SVG/ic_fluent_line_horizontal_3_16_regular.svg` |
| `ic_fluent_link_16_regular.svg` | `Link/SVG/ic_fluent_link_16_regular.svg` |
| `ic_fluent_math_formula_16_regular.svg` | `Math Formula/SVG/ic_fluent_math_formula_16_regular.svg` |
| `ic_fluent_mic_16_regular.svg` | `Mic/SVG/ic_fluent_mic_16_regular.svg` |
| `ic_fluent_money_16_regular.svg` | `Money/SVG/ic_fluent_money_16_regular.svg` |
| `ic_fluent_more_horizontal_16_regular.svg` | `More Horizontal/SVG/ic_fluent_more_horizontal_16_regular.svg` |
| `ic_fluent_number_symbol_16_regular.svg` | `Number Symbol/SVG/ic_fluent_number_symbol_16_regular.svg` |
| `ic_fluent_open_16_regular.svg` | `Open/SVG/ic_fluent_open_16_regular.svg` |
| `ic_fluent_paint_brush_16_regular.svg` | `Paint Brush/SVG/ic_fluent_paint_brush_16_regular.svg` |
| `ic_fluent_paint_bucket_16_regular.svg` | `Paint Bucket/SVG/ic_fluent_paint_bucket_16_regular.svg` |
| `ic_fluent_panel_left_20_regular.svg` | `Panel Left/SVG/ic_fluent_panel_left_20_regular.svg` |
| `ic_fluent_panel_right_20_regular.svg` | `Panel Right/SVG/ic_fluent_panel_right_20_regular.svg` |
| `ic_fluent_pin_16_regular.svg` | `Pin/SVG/ic_fluent_pin_16_regular.svg` |
| `ic_fluent_print_16_regular.svg` | `Print/SVG/ic_fluent_print_16_regular.svg` |
| `ic_fluent_save_16_regular.svg` | `Save/SVG/ic_fluent_save_16_regular.svg` |
| `ic_fluent_save_edit_20_regular.svg` | `Save Edit/SVG/ic_fluent_save_edit_20_regular.svg` |
| `ic_fluent_search_16_regular.svg` | `Search/SVG/ic_fluent_search_16_regular.svg` |
| `ic_fluent_settings_16_regular.svg` | `Settings/SVG/ic_fluent_settings_16_regular.svg` |
| `ic_fluent_square_16_regular.svg` | `Square/SVG/ic_fluent_square_16_regular.svg` |
| `ic_fluent_subtract_16_regular.svg` | `Subtract/SVG/ic_fluent_subtract_16_regular.svg` |
| `ic_fluent_table_16_regular.svg` | `Table/SVG/ic_fluent_table_16_regular.svg` |
| `ic_fluent_table_add_16_regular.svg` | `Table Add/SVG/ic_fluent_table_add_16_regular.svg` |
| `ic_fluent_table_cells_merge_16_regular.svg` | `Table Cells Merge/SVG/ic_fluent_table_cells_merge_16_regular.svg` |
| `ic_fluent_table_column_top_bottom_16_regular.svg` | `Table Column Top Bottom/SVG/ic_fluent_table_column_top_bottom_16_regular.svg` |
| `ic_fluent_table_delete_column_16_regular.svg` | `Table Delete Column/SVG/ic_fluent_table_delete_column_16_regular.svg` |
| `ic_fluent_table_delete_row_16_regular.svg` | `Table Delete Row/SVG/ic_fluent_table_delete_row_16_regular.svg` |
| `ic_fluent_table_dismiss_16_regular.svg` | `Table Dismiss/SVG/ic_fluent_table_dismiss_16_regular.svg` |
| `ic_fluent_table_freeze_column_and_row_16_regular.svg` | `Table Freeze Column And Row/SVG/ic_fluent_table_freeze_column_and_row_16_regular.svg` |
| `ic_fluent_table_simple_16_regular.svg` | `Table Simple/SVG/ic_fluent_table_simple_16_regular.svg` |
| `ic_fluent_table_stack_above_16_regular.svg` | `Table Stack Above/SVG/ic_fluent_table_stack_above_16_regular.svg` |
| `ic_fluent_table_stack_below_16_regular.svg` | `Table Stack Below/SVG/ic_fluent_table_stack_below_16_regular.svg` |
| `ic_fluent_table_stack_left_16_regular.svg` | `Table Stack Left/SVG/ic_fluent_table_stack_left_16_regular.svg` |
| `ic_fluent_table_stack_right_16_regular.svg` | `Table Stack Right/SVG/ic_fluent_table_stack_right_16_regular.svg` |
| `ic_fluent_tag_16_regular.svg` | `Tag/SVG/ic_fluent_tag_16_regular.svg` |
| `ic_fluent_text_align_center_16_regular.svg` | `Text Align Center/SVG/ic_fluent_text_align_center_16_regular.svg` |
| `ic_fluent_text_align_justify_20_regular.svg` | `Text Align Justify/SVG/ic_fluent_text_align_justify_20_regular.svg` |
| `ic_fluent_text_align_left_16_regular.svg` | `Text Align Left/SVG/ic_fluent_text_align_left_16_regular.svg` |
| `ic_fluent_text_align_right_16_regular.svg` | `Text Align Right/SVG/ic_fluent_text_align_right_16_regular.svg` |
| `ic_fluent_text_bold_16_regular.svg` | `Text Bold/SVG/ic_fluent_text_bold_16_regular.svg` |
| `ic_fluent_text_bullet_list_16_regular.svg` | `Text Bullet List/SVG/ic_fluent_text_bullet_list_16_regular.svg` |
| `ic_fluent_text_bullet_list_checkmark_20_regular.svg` | `Text Bullet List Checkmark/SVG/ic_fluent_text_bullet_list_checkmark_20_regular.svg` |
| `ic_fluent_text_bullet_list_tree_16_regular.svg` | `Text Bullet List Tree/SVG/ic_fluent_text_bullet_list_tree_16_regular.svg` |
| `ic_fluent_text_clear_formatting_16_regular.svg` | `Text Clear Formatting/SVG/ic_fluent_text_clear_formatting_16_regular.svg` |
| `ic_fluent_text_edit_style_16_regular.svg` | `Text Edit Style/SVG/ic_fluent_text_edit_style_16_regular.svg` |
| `ic_fluent_text_indent_decrease_16_regular.svg` | `Text Indent Decrease/SVG/ic_fluent_text_indent_decrease_16_regular.svg` |
| `ic_fluent_text_indent_increase_16_regular.svg` | `Text Indent Increase/SVG/ic_fluent_text_indent_increase_16_regular.svg` |
| `ic_fluent_text_italic_16_regular.svg` | `Text Italic/SVG/ic_fluent_text_italic_16_regular.svg` |
| `ic_fluent_text_line_spacing_16_regular.svg` | `Text Line Spacing/SVG/ic_fluent_text_line_spacing_16_regular.svg` |
| `ic_fluent_text_number_format_20_regular.svg` | `Text Number Format/SVG/ic_fluent_text_number_format_20_regular.svg` |
| `ic_fluent_text_number_list_ltr_16_regular.svg` | `Text Number List LTR/SVG/ic_fluent_text_number_list_ltr_16_regular.svg` |
| `ic_fluent_text_percent_16_regular.svg` | `Text Percent/SVG/ic_fluent_text_percent_16_regular.svg` |
| `ic_fluent_text_proofing_tools_20_regular.svg` | `Text Proofing Tools/SVG/ic_fluent_text_proofing_tools_20_regular.svg` |
| `ic_fluent_text_sort_ascending_16_regular.svg` | `Text Sort Ascending/SVG/ic_fluent_text_sort_ascending_16_regular.svg` |
| `ic_fluent_text_sort_descending_16_regular.svg` | `Text Sort Descending/SVG/ic_fluent_text_sort_descending_16_regular.svg` |
| `ic_fluent_text_strikethrough_16_regular.svg` | `Text Strikethrough/SVG/ic_fluent_text_strikethrough_16_regular.svg` |
| `ic_fluent_text_subscript_16_regular.svg` | `Text Subscript/SVG/ic_fluent_text_subscript_16_regular.svg` |
| `ic_fluent_text_superscript_16_regular.svg` | `Text Superscript/SVG/ic_fluent_text_superscript_16_regular.svg` |
| `ic_fluent_text_t_16_regular.svg` | `Text T/SVG/ic_fluent_text_t_16_regular.svg` |
| `ic_fluent_text_underline_16_regular.svg` | `Text Underline/SVG/ic_fluent_text_underline_16_regular.svg` |
| `ic_fluent_text_wrap_16_regular.svg` | `Text Wrap/SVG/ic_fluent_text_wrap_16_regular.svg` |
| `ic_fluent_warning_16_regular.svg` | `Warning/SVG/ic_fluent_warning_16_regular.svg` |
| `ic_fluent_window_multiple_16_regular.svg` | `Window Multiple/SVG/ic_fluent_window_multiple_16_regular.svg` |
| `ic_fluent_zoom_in_16_regular.svg` | `Zoom In/SVG/ic_fluent_zoom_in_16_regular.svg` |
| `ic_fluent_zoom_out_16_regular.svg` | `Zoom Out/SVG/ic_fluent_zoom_out_16_regular.svg` |

These additional geometries come from the same revision’s published package:

- `ic_fluent_arrow_up_right_16_regular.svg` from the published `arrow-up-right` atom.
- `ic_fluent_ink_stroke_20_regular.svg` from the published `ink-stroke` atom.
- `ic_fluent_lock_closed_16_regular.svg` from the published `lock-closed` atom.
- `ic_fluent_oval_16_regular.svg` from the published `oval` atom.
- `ic_fluent_shapes_16_regular.svg` from the published `shapes` atom.
- `ic_fluent_stamp_32_light.svg` from the published `stamp` atom.
- `ic_fluent_textbox_16_regular.svg` from the published `textbox` atom.

Do not take Fluent's file-type icons from the Microsoft CDN
(`@fluentui/react-file-type-icons`). They are under the Microsoft Fabric
Assets License, which allows their use only for Office and Office 365
development.
