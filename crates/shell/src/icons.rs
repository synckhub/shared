//! The icon library every app draws from: Fluent UI System Icons
//! (vendored, MIT) and the family's own icons.
use std::borrow::Cow;

use gpui_kit::SharedString;

/// Colour icons, drawn as images so their colours and gradients survive.
pub const COLOR_BOOK: &str = "color/book.svg";
pub const COLOR_DOCUMENT: &str = "color/document.svg";
pub const COLOR_DOCUMENT_TEXT: &str = "color/document-text.svg";
pub const COLOR_FIELDS: &str = "color/fields.svg";
pub const COLOR_FILES: &str = "color/files.svg";
pub const COLOR_FOLIO: &str = "color/folio.svg";
pub const COLOR_FOLDER_OPEN: &str = "color/folder-open.svg";
pub const COLOR_FOLDER: &str = "color/folder.svg";
pub const COLOR_IMAGE: &str = "color/image.svg";
/// A PDF among the files.
pub const COLOR_PDF: &str = "color/pdf.svg";
pub const COLOR_PDF_READER: &str = "color/pdf-reader.svg";
pub const COLOR_SLIDES: &str = "color/slides.svg";
pub const COLOR_SYNCKHUB: &str = "color/synckhub.svg";
pub const COLOR_TABLE: &str = "color/table.svg";
pub const COLOR_TEMPLATE: &str = "color/template.svg";

const COLOR_ICONS: &[(&str, &[u8])] = &[
    (
        COLOR_BOOK,
        include_bytes!("../../../vendor/fluentui-system-icons/icons/book_open_20_color.svg"),
    ),
    (
        COLOR_FILES,
        include_bytes!("../../../vendor/fluentui-system-icons/icons/document_folder_20_color.svg"),
    ),
    (
        COLOR_TEMPLATE,
        include_bytes!("../../../assets/icon/explorer/template.svg"),
    ),
    (
        COLOR_DOCUMENT,
        include_bytes!("../../../vendor/fluentui-system-icons/icons/document_20_color.svg"),
    ),
    (
        COLOR_DOCUMENT_TEXT,
        include_bytes!("../../../assets/icon/explorer/document.svg"),
    ),
    (
        COLOR_FIELDS,
        include_bytes!("../../../assets/icon/explorer/fields.svg"),
    ),
    (
        COLOR_SYNCKHUB,
        include_bytes!("../../../assets/icon/explorer/synckhub.svg"),
    ),
    (
        COLOR_FOLIO,
        include_bytes!("../../../assets/icon/explorer/folio.svg"),
    ),
    (
        COLOR_FOLDER_OPEN,
        include_bytes!("../../../assets/icon/explorer/folder-open.svg"),
    ),
    (
        COLOR_FOLDER,
        include_bytes!("../../../assets/icon/explorer/folder.svg"),
    ),
    (
        COLOR_IMAGE,
        include_bytes!("../../../vendor/fluentui-system-icons/icons/image_20_color.svg"),
    ),
    (
        COLOR_PDF,
        include_bytes!("../../../assets/icon/explorer/pdf.svg"),
    ),
    (
        COLOR_PDF_READER,
        include_bytes!("../../../assets/icon/explorer/pdf-reader.svg"),
    ),
    (
        COLOR_SLIDES,
        include_bytes!("../../../assets/icon/explorer/slides.svg"),
    ),
    (
        COLOR_TABLE,
        include_bytes!("../../../vendor/fluentui-system-icons/icons/table_20_color.svg"),
    ),
];

/// The family's own outline icons, in the Regular style.
const OUTLINE_ICONS: &[(&str, &[u8])] = &[
    // The mark of the chosen item of a menu. The library's is too thin to see.
    (
        "icons/check.svg",
        include_bytes!("../../../assets/icon/check.svg"),
    ),
    (
        regular::APPEARANCE,
        include_bytes!("../../../assets/icon/appearance.svg"),
    ),
    (
        regular::BOOK_OPEN,
        include_bytes!("../../../assets/icon/book-open.svg"),
    ),
    (
        regular::TEXT_COLOR,
        include_bytes!("../../../assets/icon/text-color.svg"),
    ),
    (
        regular::TEXT_TURN,
        include_bytes!("../../../assets/icon/text-turn.svg"),
    ),
    (
        regular::FOOTNOTE,
        include_bytes!("../../../assets/icon/footnote.svg"),
    ),
    (
        regular::QUESTION,
        include_bytes!("../../../assets/icon/question.svg"),
    ),
    (
        regular::FIELD,
        include_bytes!("../../../assets/icon/field.svg"),
    ),
    (
        regular::SYMBOL,
        include_bytes!("../../../assets/icon/symbol.svg"),
    ),
    (
        regular::CHECKBOX,
        include_bytes!("../../../assets/icon/checkbox.svg"),
    ),
    (
        regular::HEADER_FOOTER,
        include_bytes!("../../../assets/icon/header-footer.svg"),
    ),
    (
        regular::KEYBOARD,
        include_bytes!("../../../assets/icon/keyboard.svg"),
    ),
    (
        regular::SEARCH_FILES,
        include_bytes!("../../../assets/icon/search-files.svg"),
    ),
    (
        regular::PREVIEW_BESIDE,
        include_bytes!("../../../assets/icon/preview-beside.svg"),
    ),
    (
        regular::EXPAND,
        include_bytes!("../../../assets/icon/expand.svg"),
    ),
    (
        regular::TABLE_MERGE_RIGHT,
        include_bytes!("../../../assets/icon/table-merge-right.svg"),
    ),
    (
        regular::TABLE_MERGE_DOWN,
        include_bytes!("../../../assets/icon/table-merge-down.svg"),
    ),
    (
        regular::TABLE_SPLIT,
        include_bytes!("../../../assets/icon/table-split.svg"),
    ),
    (
        regular::BORDER_INSIDE,
        include_bytes!("../../../assets/icon/border-inside.svg"),
    ),
    (
        regular::TABLE_SELECT_ROW,
        include_bytes!("../../../assets/icon/table-select-row.svg"),
    ),
    (
        regular::TABLE_EQUAL_COLUMNS,
        include_bytes!("../../../assets/icon/table-equal-columns.svg"),
    ),
    (
        regular::AUTOSUM,
        include_bytes!("../../../assets/icon/sum.svg"),
    ),
    (
        regular::CONDITIONAL,
        include_bytes!("../../../assets/icon/conditional.svg"),
    ),
    (
        regular::CHART,
        include_bytes!("../../../assets/icon/chart.svg"),
    ),
    (
        regular::UNGROUP,
        include_bytes!("../../../assets/icon/ungroup.svg"),
    ),
    (
        regular::STOP,
        include_bytes!("../../../assets/icon/stop.svg"),
    ),
    (
        regular::SLIDE_TEXT,
        include_bytes!("../../../assets/icon/slide-text.svg"),
    ),
    (
        regular::SLIDE_ADD,
        include_bytes!("../../../assets/icon/slide-add.svg"),
    ),
    (
        regular::COMMENT_ADD,
        include_bytes!("../../../assets/icon/comment-add.svg"),
    ),
    (
        regular::COMMENT_CHECK,
        include_bytes!("../../../assets/icon/comment-check.svg"),
    ),
    (
        regular::MAIL,
        include_bytes!("../../../assets/icon/mail.svg"),
    ),
    (
        regular::BROOM,
        include_bytes!("../../../assets/icon/broom.svg"),
    ),
    (
        regular::TARGET,
        include_bytes!("../../../assets/icon/target.svg"),
    ),
    (
        regular::CALLOUT,
        include_bytes!("../../../assets/icon/callout.svg"),
    ),
    (
        regular::FRAME,
        include_bytes!("../../../assets/icon/frame.svg"),
    ),
    (
        regular::THUMBNAILS,
        include_bytes!("../../../assets/icon/thumbnails.svg"),
    ),
    (
        regular::ARRANGE,
        include_bytes!("../../../assets/icon/arrange.svg"),
    ),
    (
        regular::SHAPE_RECTANGLE,
        include_bytes!("../../../assets/icon/shape-rectangle.svg"),
    ),
    (
        regular::SHAPE_ROUNDED,
        include_bytes!("../../../assets/icon/shape-rounded.svg"),
    ),
    (
        regular::SHAPE_OVAL,
        include_bytes!("../../../assets/icon/shape-oval.svg"),
    ),
    (
        regular::SHAPE_TRIANGLE,
        include_bytes!("../../../assets/icon/shape-triangle.svg"),
    ),
    (
        regular::SHAPE_DIAMOND,
        include_bytes!("../../../assets/icon/shape-diamond.svg"),
    ),
    (
        regular::SHAPE_HEXAGON,
        include_bytes!("../../../assets/icon/shape-hexagon.svg"),
    ),
    (
        regular::SHAPE_PENTAGON,
        include_bytes!("../../../assets/icon/shape-pentagon.svg"),
    ),
    (
        regular::SHAPE_CHEVRON,
        include_bytes!("../../../assets/icon/shape-chevron.svg"),
    ),
    (
        regular::SHAPE_ARROW,
        include_bytes!("../../../assets/icon/shape-arrow.svg"),
    ),
    (
        regular::SHAPE_ARROW_LEFT,
        include_bytes!("../../../assets/icon/shape-arrow-left.svg"),
    ),
    (
        regular::SHAPE_ARROW_UP,
        include_bytes!("../../../assets/icon/shape-arrow-up.svg"),
    ),
    (
        regular::SHAPE_ARROW_DOWN,
        include_bytes!("../../../assets/icon/shape-arrow-down.svg"),
    ),
    (
        regular::LINE_FREE,
        include_bytes!("../../../assets/icon/line-free.svg"),
    ),
    (
        regular::LINE_ARROW,
        include_bytes!("../../../assets/icon/line-arrow.svg"),
    ),
    (
        regular::LINE_ARROWS,
        include_bytes!("../../../assets/icon/line-arrows.svg"),
    ),
    (
        regular::SHAPE_ARROW_BOTH,
        include_bytes!("../../../assets/icon/shape-arrow-both.svg"),
    ),
    (
        regular::SHAPE_RIGHT_TRIANGLE,
        include_bytes!("../../../assets/icon/shape-right-triangle.svg"),
    ),
    (
        regular::SHAPE_PARALLELOGRAM,
        include_bytes!("../../../assets/icon/shape-parallelogram.svg"),
    ),
    (
        regular::SHAPE_TRAPEZOID,
        include_bytes!("../../../assets/icon/shape-trapezoid.svg"),
    ),
    (
        regular::SHAPE_OCTAGON,
        include_bytes!("../../../assets/icon/shape-octagon.svg"),
    ),
    (
        regular::SHAPE_PLUS,
        include_bytes!("../../../assets/icon/shape-plus.svg"),
    ),
    (
        regular::SHAPE_STAR,
        include_bytes!("../../../assets/icon/shape-star.svg"),
    ),
    (
        regular::SHAPE_CALLOUT,
        include_bytes!("../../../assets/icon/shape-callout.svg"),
    ),
    (
        regular::SHAPE_BRACE_LEFT,
        include_bytes!("../../../assets/icon/shape-brace-left.svg"),
    ),
    (
        regular::SHAPE_BRACE_RIGHT,
        include_bytes!("../../../assets/icon/shape-brace-right.svg"),
    ),
    (
        regular::SHAPE_BRACKET_LEFT,
        include_bytes!("../../../assets/icon/shape-bracket-left.svg"),
    ),
    (
        regular::SHAPE_BRACKET_RIGHT,
        include_bytes!("../../../assets/icon/shape-bracket-right.svg"),
    ),
    (
        regular::LINE_ARROW_START,
        include_bytes!("../../../assets/icon/line-arrow-start.svg"),
    ),
    (
        regular::LINE_SOLID,
        include_bytes!("../../../assets/icon/line-solid.svg"),
    ),
    (
        regular::LINE_DASHED,
        include_bytes!("../../../assets/icon/line-dashed.svg"),
    ),
    (
        regular::LINE_DOTTED,
        include_bytes!("../../../assets/icon/line-dotted.svg"),
    ),
    (
        regular::LINE_UP_LEFT,
        include_bytes!("../../../assets/icon/line-up-left.svg"),
    ),
    (
        regular::LINE_UP_CENTER,
        include_bytes!("../../../assets/icon/line-up-center.svg"),
    ),
    (
        regular::LINE_UP_RIGHT,
        include_bytes!("../../../assets/icon/line-up-right.svg"),
    ),
    (
        regular::LINE_UP_TOP,
        include_bytes!("../../../assets/icon/line-up-top.svg"),
    ),
    (
        regular::LINE_UP_MIDDLE,
        include_bytes!("../../../assets/icon/line-up-middle.svg"),
    ),
    (
        regular::LINE_UP_BOTTOM,
        include_bytes!("../../../assets/icon/line-up-bottom.svg"),
    ),
    (
        regular::COLUMN_WIDTH,
        include_bytes!("../../../assets/icon/column-width.svg"),
    ),
    (
        regular::ROW_HEIGHT,
        include_bytes!("../../../assets/icon/row-height.svg"),
    ),
    (
        regular::ROWS_COLUMNS,
        include_bytes!("../../../assets/icon/rows-columns.svg"),
    ),
    (
        regular::SLIDE_LAYOUT,
        include_bytes!("../../../assets/icon/slide-layout.svg"),
    ),
    (
        regular::SPACE_ACROSS,
        include_bytes!("../../../assets/icon/space-across.svg"),
    ),
    (
        regular::SPACE_DOWN,
        include_bytes!("../../../assets/icon/space-down.svg"),
    ),
    (
        regular::FORWARD,
        include_bytes!("../../../assets/icon/forward.svg"),
    ),
    (
        regular::BACKWARD,
        include_bytes!("../../../assets/icon/backward.svg"),
    ),
    (
        regular::TURN,
        include_bytes!("../../../assets/icon/turn.svg"),
    ),
    (
        regular::ROTATE_RIGHT,
        include_bytes!("../../../assets/icon/rotate-right.svg"),
    ),
    (
        regular::ROTATE_LEFT,
        include_bytes!("../../../assets/icon/rotate-left.svg"),
    ),
    (
        regular::FLIP_ACROSS,
        include_bytes!("../../../assets/icon/flip-across.svg"),
    ),
    (
        regular::FLIP_DOWN,
        include_bytes!("../../../assets/icon/flip-down.svg"),
    ),
    (
        regular::ALIGN_TO_SLIDE,
        include_bytes!("../../../assets/icon/align-to-slide.svg"),
    ),
    (
        regular::GUIDES,
        include_bytes!("../../../assets/icon/guides.svg"),
    ),
    (
        regular::SPLIT_VIEW,
        include_bytes!("../../../assets/icon/split-view.svg"),
    ),
    (
        regular::GRIDLINES,
        include_bytes!("../../../assets/icon/gridlines.svg"),
    ),
    (
        regular::TO_FRONT,
        include_bytes!("../../../assets/icon/to-front.svg"),
    ),
    (
        regular::TO_BACK,
        include_bytes!("../../../assets/icon/to-back.svg"),
    ),
    (
        regular::PRESENT,
        include_bytes!("../../../assets/icon/present.svg"),
    ),
    (
        regular::PRESENT_START,
        include_bytes!("../../../assets/icon/present-start.svg"),
    ),
    (
        regular::ANIMATE,
        include_bytes!("../../../assets/icon/animate.svg"),
    ),
    (
        regular::TRANSITION,
        include_bytes!("../../../assets/icon/transition.svg"),
    ),
    (
        regular::PLAY,
        include_bytes!("../../../assets/icon/play.svg"),
    ),
    (
        regular::SPEAKER_NOTES,
        include_bytes!("../../../assets/icon/speaker-notes.svg"),
    ),
    (
        regular::CROP,
        include_bytes!("../../../assets/icon/crop.svg"),
    ),
    (
        regular::SHRINK,
        include_bytes!("../../../assets/icon/shrink.svg"),
    ),
    (
        regular::FLATTEN,
        include_bytes!("../../../assets/icon/flatten.svg"),
    ),
    (
        regular::TOOLS,
        include_bytes!("../../../assets/icon/toolbox.svg"),
    ),
    (
        regular::FORMAT,
        include_bytes!("../../../assets/icon/format.svg"),
    ),
    (
        regular::CLAUDE,
        include_bytes!("../../../assets/icon/claude.svg"),
    ),
    (
        regular::LANGUAGE,
        include_bytes!("../../../assets/icon/language.svg"),
    ),
    (
        regular::CHATGPT,
        include_bytes!("../../../assets/icon/chatgpt.svg"),
    ),
];

macro_rules! regular_icons {
    ($($name:ident => $file:literal),+ $(,)?) => {
        pub mod regular {
            pub const APPEARANCE: &str = "outline/appearance.svg";
            pub const BOOK_OPEN: &str = "outline/book-open.svg";
            pub const TEXT_COLOR: &str = "outline/text-color.svg";
            pub const LANGUAGE: &str = "outline/language.svg";
            pub const TEXT_TURN: &str = "outline/text-turn.svg";
            pub const FOOTNOTE: &str = "outline/footnote.svg";
            pub const QUESTION: &str = "outline/question.svg";
            pub const FIELD: &str = "outline/field.svg";
            pub const SYMBOL: &str = "outline/symbol.svg";
            pub const CHECKBOX: &str = "outline/checkbox.svg";
            pub const HEADER_FOOTER: &str = "outline/header-footer.svg";
            pub const KEYBOARD: &str = "outline/keyboard.svg";
            /// Give one part of the window all its room.
            pub const EXPAND: &str = "outline/expand.svg";
            /// Search in the files of the folder. A plain magnifier finds in the
            /// document.
            pub const SEARCH_FILES: &str = "outline/search-files.svg";
            pub const PREVIEW_BESIDE: &str = "outline/preview-beside.svg";
            pub const TABLE_MERGE_RIGHT: &str = "outline/table-merge-right.svg";
            pub const TABLE_MERGE_DOWN: &str = "outline/table-merge-down.svg";
            pub const TABLE_SPLIT: &str = "outline/table-split.svg";
            pub const BORDER_INSIDE: &str = "outline/border-inside.svg";
            pub const TABLE_SELECT_ROW: &str = "outline/table-select-row.svg";
            pub const TABLE_EQUAL_COLUMNS: &str = "outline/table-equal-columns.svg";
            pub const AUTOSUM: &str = "outline/sum.svg";
            /// Some cells look different because of their values.
            pub const CONDITIONAL: &str = "outline/conditional.svg";
            pub const CHART: &str = "outline/chart.svg";
            pub const UNGROUP: &str = "outline/ungroup.svg";
            pub const STOP: &str = "outline/stop.svg";
            pub const SLIDE_TEXT: &str = "outline/slide-text.svg";
            pub const SLIDE_ADD: &str = "outline/slide-add.svg";
            pub const COMMENT_ADD: &str = "outline/comment-add.svg";
            pub const COMMENT_CHECK: &str = "outline/comment-check.svg";
            pub const MAIL: &str = "outline/mail.svg";
            pub const BROOM: &str = "outline/broom.svg";
            pub const TARGET: &str = "outline/target.svg";
            pub const CALLOUT: &str = "outline/callout.svg";
            pub const FRAME: &str = "outline/frame.svg";
            pub const THUMBNAILS: &str = "outline/thumbnails.svg";
            pub const ARRANGE: &str = "outline/arrange.svg";
            pub const SHAPE_RECTANGLE: &str = "outline/shape-rectangle.svg";
            pub const SHAPE_ROUNDED: &str = "outline/shape-rounded.svg";
            pub const SHAPE_OVAL: &str = "outline/shape-oval.svg";
            pub const SHAPE_TRIANGLE: &str = "outline/shape-triangle.svg";
            pub const SHAPE_DIAMOND: &str = "outline/shape-diamond.svg";
            pub const SHAPE_HEXAGON: &str = "outline/shape-hexagon.svg";
            pub const SHAPE_PENTAGON: &str = "outline/shape-pentagon.svg";
            pub const SHAPE_CHEVRON: &str = "outline/shape-chevron.svg";
            pub const SHAPE_ARROW: &str = "outline/shape-arrow.svg";
            pub const SHAPE_ARROW_LEFT: &str = "outline/shape-arrow-left.svg";
            pub const SHAPE_ARROW_UP: &str = "outline/shape-arrow-up.svg";
            pub const SHAPE_ARROW_DOWN: &str = "outline/shape-arrow-down.svg";
            pub const LINE_FREE: &str = "outline/line-free.svg";
            pub const LINE_ARROW: &str = "outline/line-arrow.svg";
            pub const LINE_ARROWS: &str = "outline/line-arrows.svg";
            pub const SHAPE_ARROW_BOTH: &str = "outline/shape-arrow-both.svg";
            pub const SHAPE_RIGHT_TRIANGLE: &str = "outline/shape-right-triangle.svg";
            pub const SHAPE_PARALLELOGRAM: &str = "outline/shape-parallelogram.svg";
            pub const SHAPE_TRAPEZOID: &str = "outline/shape-trapezoid.svg";
            pub const SHAPE_OCTAGON: &str = "outline/shape-octagon.svg";
            pub const SHAPE_PLUS: &str = "outline/shape-plus.svg";
            pub const SHAPE_STAR: &str = "outline/shape-star.svg";
            pub const SHAPE_CALLOUT: &str = "outline/shape-callout.svg";
            pub const SHAPE_BRACE_LEFT: &str = "outline/shape-brace-left.svg";
            pub const SHAPE_BRACE_RIGHT: &str = "outline/shape-brace-right.svg";
            pub const SHAPE_BRACKET_LEFT: &str = "outline/shape-bracket-left.svg";
            pub const SHAPE_BRACKET_RIGHT: &str = "outline/shape-bracket-right.svg";
            pub const LINE_ARROW_START: &str = "outline/line-arrow-start.svg";
            pub const LINE_SOLID: &str = "outline/line-solid.svg";
            pub const LINE_DASHED: &str = "outline/line-dashed.svg";
            pub const LINE_DOTTED: &str = "outline/line-dotted.svg";
            pub const PRESENT: &str = "outline/present.svg";
            pub const PRESENT_START: &str = "outline/present-start.svg";
            pub const ANIMATE: &str = "outline/animate.svg";
            pub const TRANSITION: &str = "outline/transition.svg";
            pub const PLAY: &str = "outline/play.svg";
            pub const SPEAKER_NOTES: &str = "outline/speaker-notes.svg";
            pub const CROP: &str = "outline/crop.svg";
            pub const SHRINK: &str = "outline/shrink.svg";
            pub const FLATTEN: &str = "outline/flatten.svg";
            pub const TOOLS: &str = "outline/toolbox.svg";
            pub const LINE_UP_LEFT: &str = "outline/line-up-left.svg";
            pub const LINE_UP_CENTER: &str = "outline/line-up-center.svg";
            pub const LINE_UP_RIGHT: &str = "outline/line-up-right.svg";
            pub const LINE_UP_TOP: &str = "outline/line-up-top.svg";
            pub const LINE_UP_MIDDLE: &str = "outline/line-up-middle.svg";
            pub const LINE_UP_BOTTOM: &str = "outline/line-up-bottom.svg";
            pub const COLUMN_WIDTH: &str = "outline/column-width.svg";
            pub const ROW_HEIGHT: &str = "outline/row-height.svg";
            pub const ROWS_COLUMNS: &str = "outline/rows-columns.svg";
            pub const SLIDE_LAYOUT: &str = "outline/slide-layout.svg";
            pub const SPACE_ACROSS: &str = "outline/space-across.svg";
            pub const SPACE_DOWN: &str = "outline/space-down.svg";
            pub const FORWARD: &str = "outline/forward.svg";
            pub const BACKWARD: &str = "outline/backward.svg";
            pub const TURN: &str = "outline/turn.svg";
            pub const ROTATE_RIGHT: &str = "outline/rotate-right.svg";
            pub const ROTATE_LEFT: &str = "outline/rotate-left.svg";
            pub const FLIP_ACROSS: &str = "outline/flip-across.svg";
            pub const FLIP_DOWN: &str = "outline/flip-down.svg";
            pub const ALIGN_TO_SLIDE: &str = "outline/align-to-slide.svg";
            pub const GUIDES: &str = "outline/guides.svg";
            pub const GRIDLINES: &str = "outline/gridlines.svg";
            pub const SPLIT_VIEW: &str = "outline/split-view.svg";
            pub const TO_FRONT: &str = "outline/to-front.svg";
            pub const TO_BACK: &str = "outline/to-back.svg";
            pub const FORMAT: &str = "outline/format.svg";
            pub const CLAUDE: &str = "outline/claude.svg";
            pub const CHATGPT: &str = "outline/chatgpt.svg";
            $(pub const $name: &str = concat!("regular/", $file);)+
        }
        const REGULAR_ICONS: &[(&str, &[u8])] = &[
            $((regular::$name, include_bytes!(concat!(
                "../../../vendor/fluentui-system-icons/regular/", $file
            )))),+
        ];
    };
}

regular_icons! {
    ADD => "ic_fluent_add_16_regular.svg",
    ALIGN_BOTTOM => "ic_fluent_align_bottom_16_regular.svg",
    ALIGN_CENTER_VERTICAL => "ic_fluent_align_center_vertical_16_regular.svg",
    ALIGN_TOP => "ic_fluent_align_top_16_regular.svg",
    ARROW_COUNTERCLOCKWISE => "ic_fluent_arrow_counterclockwise_16_regular.svg",
    ARROW_DOWN => "ic_fluent_arrow_down_16_regular.svg",
    ARROW_EXPORT => "ic_fluent_arrow_export_16_regular.svg",
    ARROW_FIT => "ic_fluent_arrow_fit_16_regular.svg",
    ARROW_IMPORT => "ic_fluent_arrow_import_16_regular.svg",
    ARROW_LEFT => "ic_fluent_arrow_left_16_regular.svg",
    ARROW_REDO => "ic_fluent_arrow_redo_16_regular.svg",
    ARROW_REPEAT_ALL => "ic_fluent_arrow_repeat_all_16_regular.svg",
    ARROW_RIGHT => "ic_fluent_arrow_right_16_regular.svg",
    ARROW_SWAP => "ic_fluent_arrow_swap_16_regular.svg",
    ARROW_UNDO => "ic_fluent_arrow_undo_16_regular.svg",
    ARROW_UP => "ic_fluent_arrow_up_16_regular.svg",
    ARROW_UP_RIGHT => "ic_fluent_arrow_up_right_16_regular.svg",
    BORDER_ALL => "ic_fluent_border_all_16_regular.svg",
    BORDER_BOTTOM => "ic_fluent_border_bottom_20_regular.svg",
    BORDER_LEFT => "ic_fluent_border_left_20_regular.svg",
    BORDER_NONE => "ic_fluent_border_none_16_regular.svg",
    BORDER_OUTSIDE => "ic_fluent_border_outside_20_regular.svg",
    BORDER_RIGHT => "ic_fluent_border_right_20_regular.svg",
    BORDER_TOP => "ic_fluent_border_top_20_regular.svg",
    BORDER_TOP_BOTTOM_DOUBLE => "ic_fluent_border_top_bottom_double_20_regular.svg",
    CALCULATOR => "ic_fluent_calculator_16_regular.svg",
    CALENDAR => "ic_fluent_calendar_16_regular.svg",
    CHAT_SPARKLE => "ic_fluent_chat_sparkle_16_regular.svg",
    CHECKMARK => "ic_fluent_checkmark_16_regular.svg",
    CHECKMARK_CIRCLE => "ic_fluent_checkmark_circle_16_regular.svg",
    CHEVRON_DOWN => "ic_fluent_chevron_down_16_regular.svg",
    CHEVRON_LEFT => "ic_fluent_chevron_left_16_regular.svg",
    CHEVRON_RIGHT => "ic_fluent_chevron_right_16_regular.svg",
    CHEVRON_UP => "ic_fluent_chevron_up_16_regular.svg",
    CLIPBOARD_PASTE => "ic_fluent_clipboard_paste_16_regular.svg",
    CLOCK => "ic_fluent_clock_16_regular.svg",
    CODE => "ic_fluent_code_16_regular.svg",
    COMMENT => "ic_fluent_comment_16_regular.svg",
    COPY => "ic_fluent_copy_16_regular.svg",
    CUT => "ic_fluent_cut_16_regular.svg",
    DATABASE => "ic_fluent_database_16_regular.svg",
    DATA_BAR => "ic_fluent_data_bar_vertical_16_regular.svg",
    DECIMAL_ARROW_LEFT => "ic_fluent_decimal_arrow_left_20_regular.svg",
    DECIMAL_ARROW_RIGHT => "ic_fluent_decimal_arrow_right_20_regular.svg",
    DELETE => "ic_fluent_delete_16_regular.svg",
    DISMISS => "ic_fluent_dismiss_16_regular.svg",
    DISMISS_CIRCLE => "ic_fluent_dismiss_circle_16_regular.svg",
    DOCUMENT => "ic_fluent_document_16_regular.svg",
    DOCUMENT_ADD => "ic_fluent_document_add_16_regular.svg",
    DOCUMENT_ARROW_LEFT => "ic_fluent_document_arrow_left_16_regular.svg",
    DOCUMENT_EDIT => "ic_fluent_document_edit_16_regular.svg",
    DOCUMENT_MARGINS => "ic_fluent_document_margins_20_regular.svg",
    DOCUMENT_MULTIPLE => "ic_fluent_document_multiple_16_regular.svg",
    DOCUMENT_PAGE_BREAK => "ic_fluent_document_page_break_20_regular.svg",
    DOCUMENT_PDF => "ic_fluent_document_pdf_16_regular.svg",
    DOCUMENT_SETTINGS => "ic_fluent_document_settings_16_regular.svg",
    DOCUMENT_TABLE => "ic_fluent_document_table_16_regular.svg",
    DOCUMENT_TEXT => "ic_fluent_document_text_16_regular.svg",
    DOCUMENT_WORD => "ic_fluent_document_word_16_regular.svg",
    EDIT => "ic_fluent_edit_16_regular.svg",
    EYE => "ic_fluent_eye_16_regular.svg",
    EYE_OFF => "ic_fluent_eye_off_16_regular.svg",
    FILTER => "ic_fluent_filter_16_regular.svg",
    FILTER_DISMISS => "ic_fluent_filter_dismiss_16_regular.svg",
    FLOW => "ic_fluent_flow_16_regular.svg",
    FOLDER => "ic_fluent_folder_16_regular.svg",
    FOLDER_ADD => "ic_fluent_folder_add_16_regular.svg",
    FOLDER_OPEN => "ic_fluent_folder_open_16_regular.svg",
    FONT_DECREASE => "ic_fluent_font_decrease_20_regular.svg",
    FONT_INCREASE => "ic_fluent_font_increase_20_regular.svg",
    GRID => "ic_fluent_grid_16_regular.svg",
    GROUP => "ic_fluent_group_20_regular.svg",
    HIGHLIGHT => "ic_fluent_highlight_16_regular.svg",
    HISTORY => "ic_fluent_history_16_regular.svg",
    IMAGE => "ic_fluent_image_16_regular.svg",
    IMAGE_ALT_TEXT => "ic_fluent_image_alt_text_16_regular.svg",
    INK_STROKE => "ic_fluent_ink_stroke_20_regular.svg",
    LINE_HORIZONTAL => "ic_fluent_line_horizontal_1_16_regular.svg",
    LINE_HORIZONTAL_3 => "ic_fluent_line_horizontal_3_16_regular.svg",
    LINK => "ic_fluent_link_16_regular.svg",
    LOCK_CLOSED => "ic_fluent_lock_closed_16_regular.svg",
    MATH_FORMULA => "ic_fluent_math_formula_16_regular.svg",
    MIC => "ic_fluent_mic_16_regular.svg",
    MONEY => "ic_fluent_money_16_regular.svg",
    MORE_HORIZONTAL => "ic_fluent_more_horizontal_16_regular.svg",
    NUMBER_SYMBOL => "ic_fluent_number_symbol_16_regular.svg",
    OPEN => "ic_fluent_open_16_regular.svg",
    OVAL => "ic_fluent_oval_16_regular.svg",
    PAINT_BRUSH => "ic_fluent_paint_brush_16_regular.svg",
    PAINT_BUCKET => "ic_fluent_paint_bucket_16_regular.svg",
    PANEL_LEFT => "ic_fluent_panel_left_20_regular.svg",
    PANEL_RIGHT => "ic_fluent_panel_right_20_regular.svg",
    PERCENT => "ic_fluent_text_percent_16_regular.svg",
    PIN => "ic_fluent_pin_16_regular.svg",
    PRINT => "ic_fluent_print_16_regular.svg",
    SAVE => "ic_fluent_save_16_regular.svg",
    SAVE_EDIT => "ic_fluent_save_edit_20_regular.svg",
    SEARCH => "ic_fluent_search_16_regular.svg",
    SETTINGS => "ic_fluent_settings_16_regular.svg",
    SHAPES => "ic_fluent_shapes_16_regular.svg",
    SQUARE => "ic_fluent_square_16_regular.svg",
    STAMP => "ic_fluent_stamp_32_light.svg",
    SUBTRACT => "ic_fluent_subtract_16_regular.svg",
    TABLE => "ic_fluent_table_16_regular.svg",
    TABLE_ADD => "ic_fluent_table_add_16_regular.svg",
    TABLE_CELLS_MERGE => "ic_fluent_table_cells_merge_16_regular.svg",
    TABLE_COLUMN_TOP_BOTTOM => "ic_fluent_table_column_top_bottom_16_regular.svg",
    TABLE_DELETE_COLUMN => "ic_fluent_table_delete_column_16_regular.svg",
    TABLE_DELETE_ROW => "ic_fluent_table_delete_row_16_regular.svg",
    TABLE_DISMISS => "ic_fluent_table_dismiss_16_regular.svg",
    TABLE_FREEZE => "ic_fluent_table_freeze_column_and_row_16_regular.svg",
    TABLE_SIMPLE => "ic_fluent_table_simple_16_regular.svg",
    TABLE_STACK_ABOVE => "ic_fluent_table_stack_above_16_regular.svg",
    TABLE_STACK_BELOW => "ic_fluent_table_stack_below_16_regular.svg",
    TABLE_STACK_LEFT => "ic_fluent_table_stack_left_16_regular.svg",
    TABLE_STACK_RIGHT => "ic_fluent_table_stack_right_16_regular.svg",
    TAG => "ic_fluent_tag_16_regular.svg",
    TEXTBOX => "ic_fluent_textbox_16_regular.svg",
    TEXT_ALIGN_CENTER => "ic_fluent_text_align_center_16_regular.svg",
    TEXT_ALIGN_JUSTIFY => "ic_fluent_text_align_justify_20_regular.svg",
    TEXT_ALIGN_LEFT => "ic_fluent_text_align_left_16_regular.svg",
    TEXT_ALIGN_RIGHT => "ic_fluent_text_align_right_16_regular.svg",
    TEXT_BOLD => "ic_fluent_text_bold_16_regular.svg",
    TEXT_BULLET_LIST => "ic_fluent_text_bullet_list_16_regular.svg",
    TEXT_BULLET_LIST_CHECKMARK => "ic_fluent_text_bullet_list_checkmark_20_regular.svg",
    TEXT_BULLET_LIST_TREE => "ic_fluent_text_bullet_list_tree_16_regular.svg",
    TEXT_CLEAR_FORMATTING => "ic_fluent_text_clear_formatting_16_regular.svg",
    TEXT_EDIT_STYLE => "ic_fluent_text_edit_style_16_regular.svg",
    TEXT_INDENT_DECREASE => "ic_fluent_text_indent_decrease_16_regular.svg",
    TEXT_INDENT_INCREASE => "ic_fluent_text_indent_increase_16_regular.svg",
    TEXT_ITALIC => "ic_fluent_text_italic_16_regular.svg",
    TEXT_LINE_SPACING => "ic_fluent_text_line_spacing_16_regular.svg",
    TEXT_NUMBER_FORMAT => "ic_fluent_text_number_format_20_regular.svg",
    TEXT_NUMBER_LIST_LTR => "ic_fluent_text_number_list_ltr_16_regular.svg",
    TEXT_PROOFING => "ic_fluent_text_proofing_tools_20_regular.svg",
    TEXT_SORT_ASCENDING => "ic_fluent_text_sort_ascending_16_regular.svg",
    TEXT_SORT_DESCENDING => "ic_fluent_text_sort_descending_16_regular.svg",
    TEXT_STRIKETHROUGH => "ic_fluent_text_strikethrough_16_regular.svg",
    TEXT_SUBSCRIPT => "ic_fluent_text_subscript_16_regular.svg",
    TEXT_SUPERSCRIPT => "ic_fluent_text_superscript_16_regular.svg",
    TEXT_T => "ic_fluent_text_t_16_regular.svg",
    TEXT_UNDERLINE => "ic_fluent_text_underline_16_regular.svg",
    TEXT_WRAP => "ic_fluent_text_wrap_16_regular.svg",
    WARNING => "ic_fluent_warning_16_regular.svg",
    WINDOW_MULTIPLE => "ic_fluent_window_multiple_16_regular.svg",
    ZOOM_IN => "ic_fluent_zoom_in_16_regular.svg",
    ZOOM_OUT => "ic_fluent_zoom_out_16_regular.svg",
}

/// The icon of a command in the ribbon, which has colours of its own, by the
/// icon that the rest of the app shows for it.
macro_rules! ribbon_icons {
    ($($name:ident => $file:literal),+ $(,)?) => {
        const RIBBON_ICONS: &[(&str, &str, &[u8])] = &[
            $((regular::$name, concat!("ribbon/", $file, ".svg"), include_bytes!(concat!(
                "../../../assets/icon/ribbon/", $file, ".svg"
            )))),+
        ];
    };
}

ribbon_icons! {
    ADD => "add",
    ALIGN_BOTTOM => "align-bottom",
    ALIGN_CENTER_VERTICAL => "align-middle",
    ALIGN_TOP => "align-top",
    ALIGN_TO_SLIDE => "align-to-slide",
    ANIMATE => "animate",
    ARRANGE => "arrange",
    ARROW_DOWN => "arrow-down",
    ARROW_EXPORT => "export",
    ARROW_FIT => "arrow-fit",
    ARROW_REDO => "redo",
    ARROW_REPEAT_ALL => "repeat",
    ARROW_SWAP => "replace",
    ARROW_UNDO => "undo",
    ARROW_UP => "arrow-up",
    AUTOSUM => "sum",
    BACKWARD => "backward",
    BOOK_OPEN => "book-open",
    BORDER_ALL => "borders",
    BORDER_BOTTOM => "border-bottom",
    BORDER_INSIDE => "border-inside",
    BORDER_LEFT => "border-left",
    BORDER_NONE => "border-none",
    BORDER_OUTSIDE => "border-outside",
    BORDER_RIGHT => "border-right",
    BORDER_TOP => "border-top",
    BORDER_TOP_BOTTOM_DOUBLE => "border-top-bottom-double",
    BROOM => "broom",
    CALCULATOR => "calculator",
    CALENDAR => "calendar",
    CALLOUT => "callout",
    CHART => "chart",
    CHAT_SPARKLE => "chat-sparkle",
    CHECKBOX => "checkbox",
    CHECKMARK => "checkmark",
    CHECKMARK_CIRCLE => "checkmark-circle",
    CLIPBOARD_PASTE => "paste",
    CLOCK => "clock",
    COLUMN_WIDTH => "column-width",
    COMMENT => "comment",
    COMMENT_ADD => "comment-add",
    COMMENT_CHECK => "comment-check",
    CONDITIONAL => "conditional-formatting",
    COPY => "copy",
    CROP => "crop",
    CUT => "cut",
    DATA_BAR => "report",
    DECIMAL_ARROW_LEFT => "decimal-arrow-left",
    DECIMAL_ARROW_RIGHT => "decimal-arrow-right",
    DELETE => "delete",
    DISMISS => "dismiss",
    DISMISS_CIRCLE => "dismiss-circle",
    DOCUMENT => "document",
    DOCUMENT_ADD => "document-add",
    DOCUMENT_EDIT => "document-edit",
    DOCUMENT_MULTIPLE => "document-multiple",
    DOCUMENT_PAGE_BREAK => "document-page-break",
    DOCUMENT_PDF => "pdf-document",
    DOCUMENT_SETTINGS => "document-settings",
    DOCUMENT_TABLE => "spreadsheet",
    DOCUMENT_TEXT => "document-text",
    DOCUMENT_WORD => "word-document",
    EDIT => "edit",
    EYE => "eye",
    EYE_OFF => "eye-off",
    FIELD => "field",
    FILTER => "filter",
    FILTER_DISMISS => "filter-dismiss",
    FLIP_ACROSS => "flip-across",
    FLIP_DOWN => "flip-down",
    FLOW => "flow",
    FOLDER_ADD => "folder-add",
    FOLDER_OPEN => "folder-open",
    FOOTNOTE => "footnote",
    FORMAT => "format",
    FORWARD => "forward",
    FRAME => "frame",
    GRID => "grid",
    GRIDLINES => "gridlines",
    GROUP => "group",
    GUIDES => "guides",
    HEADER_FOOTER => "header-footer",
    HIGHLIGHT => "highlight",
    HISTORY => "history",
    IMAGE => "picture",
    IMAGE_ALT_TEXT => "image-alt-text",
    LANGUAGE => "language",
    LINE_ARROW => "line-arrow",
    LINE_ARROWS => "line-arrows",
    LINE_ARROW_START => "line-arrow-start",
    LINE_DASHED => "line-dashed",
    LINE_DOTTED => "line-dotted",
    LINE_FREE => "line-free",
    LINE_HORIZONTAL => "line-horizontal",
    LINE_SOLID => "line-solid",
    LINE_UP_BOTTOM => "line-up-bottom",
    LINE_UP_CENTER => "line-up-center",
    LINE_UP_LEFT => "line-up-left",
    LINE_UP_MIDDLE => "line-up-middle",
    LINE_UP_RIGHT => "line-up-right",
    LINE_UP_TOP => "line-up-top",
    LINK => "link",
    LOCK_CLOSED => "lock-closed",
    MAIL => "mail",
    MATH_FORMULA => "function",
    MONEY => "money",
    NUMBER_SYMBOL => "number-symbol",
    OPEN => "open",
    OVAL => "oval",
    PAINT_BRUSH => "format-painter",
    PAINT_BUCKET => "fill-color",
    PERCENT => "percent",
    PIN => "pin",
    PLAY => "play",
    PRESENT => "present",
    PRESENT_START => "present-start",
    PRINT => "print",
    QUESTION => "question",
    ROTATE_LEFT => "rotate-left",
    ROTATE_RIGHT => "rotate-right",
    ROWS_COLUMNS => "rows-columns",
    ROW_HEIGHT => "row-height",
    SAVE => "save",
    SAVE_EDIT => "save-edit",
    SEARCH => "search",
    SHAPES => "shapes",
    SHAPE_ARROW => "shape-arrow",
    SHAPE_ARROW_BOTH => "shape-arrow-both",
    SHAPE_ARROW_DOWN => "shape-arrow-down",
    SHAPE_ARROW_LEFT => "shape-arrow-left",
    SHAPE_ARROW_UP => "shape-arrow-up",
    SHAPE_BRACE_LEFT => "shape-brace-left",
    SHAPE_BRACE_RIGHT => "shape-brace-right",
    SHAPE_BRACKET_LEFT => "shape-bracket-left",
    SHAPE_BRACKET_RIGHT => "shape-bracket-right",
    SHAPE_CALLOUT => "shape-callout",
    SHAPE_CHEVRON => "shape-chevron",
    SHAPE_DIAMOND => "shape-diamond",
    SHAPE_HEXAGON => "shape-hexagon",
    SHAPE_OCTAGON => "shape-octagon",
    SHAPE_OVAL => "shape-oval",
    SHAPE_PARALLELOGRAM => "shape-parallelogram",
    SHAPE_PENTAGON => "shape-pentagon",
    SHAPE_PLUS => "shape-plus",
    SHAPE_RECTANGLE => "shape-rectangle",
    SHAPE_RIGHT_TRIANGLE => "shape-right-triangle",
    SHAPE_ROUNDED => "shape-rounded",
    SHAPE_STAR => "shape-star",
    SHAPE_TRAPEZOID => "shape-trapezoid",
    SHAPE_TRIANGLE => "shape-triangle",
    SLIDE_ADD => "slide-add",
    SLIDE_LAYOUT => "slide-layout",
    SLIDE_TEXT => "slide-text",
    SPACE_ACROSS => "space-across",
    SPACE_DOWN => "space-down",
    SPEAKER_NOTES => "speaker-notes",
    SPLIT_VIEW => "split-view",
    SYMBOL => "symbol",
    TABLE => "table",
    TABLE_ADD => "table-add",
    TABLE_CELLS_MERGE => "merge-cells",
    TABLE_COLUMN_TOP_BOTTOM => "split-text",
    TABLE_DELETE_COLUMN => "table-delete-column",
    TABLE_DELETE_ROW => "table-delete-row",
    TABLE_DISMISS => "table-delete",
    TABLE_EQUAL_COLUMNS => "table-equal-columns",
    TABLE_FREEZE => "table-freeze",
    TABLE_MERGE_DOWN => "table-merge-down",
    TABLE_MERGE_RIGHT => "table-merge-right",
    TABLE_SELECT_ROW => "table-select-row",
    TABLE_SIMPLE => "table-simple",
    TABLE_SPLIT => "table-split",
    TABLE_STACK_ABOVE => "table-stack-above",
    TABLE_STACK_BELOW => "table-stack-below",
    TABLE_STACK_LEFT => "table-stack-left",
    TABLE_STACK_RIGHT => "table-stack-right",
    TAG => "tag",
    TARGET => "target",
    TEXTBOX => "textbox",
    TEXT_ALIGN_CENTER => "align-center",
    TEXT_ALIGN_JUSTIFY => "justify",
    TEXT_ALIGN_LEFT => "align-left",
    TEXT_ALIGN_RIGHT => "align-right",
    TEXT_BOLD => "bold",
    TEXT_BULLET_LIST => "bullet-list",
    TEXT_BULLET_LIST_CHECKMARK => "limit",
    TEXT_BULLET_LIST_TREE => "text-bullet-list-tree",
    TEXT_CLEAR_FORMATTING => "clear-formatting",
    TEXT_COLOR => "text-color",
    TEXT_EDIT_STYLE => "edit-text",
    TEXT_INDENT_DECREASE => "outdent",
    TEXT_INDENT_INCREASE => "indent",
    TEXT_ITALIC => "italic",
    TEXT_LINE_SPACING => "sort-by",
    TEXT_NUMBER_FORMAT => "text-number-format",
    TEXT_NUMBER_LIST_LTR => "numbered-list",
    TEXT_PROOFING => "spelling",
    TEXT_SORT_ASCENDING => "sort",
    TEXT_SORT_DESCENDING => "sort-descending",
    TEXT_STRIKETHROUGH => "strikethrough",
    TEXT_SUBSCRIPT => "subscript",
    TEXT_SUPERSCRIPT => "superscript",
    TEXT_T => "insert-text",
    TEXT_TURN => "turn-text",
    TEXT_UNDERLINE => "underline",
    TEXT_WRAP => "wrap",
    THUMBNAILS => "thumbnails",
    TO_BACK => "to-back",
    TO_FRONT => "to-front",
    TRANSITION => "transition",
    UNGROUP => "ungroup",
}

/// The name and the drawing of an icon in the ribbon. Its lines are in the
/// current colour and its other colours are those for a light ground.
pub fn ribbon(glyph: &str) -> Option<(&'static str, &'static str)> {
    let (_, name, svg) = RIBBON_ICONS.iter().find(|(of, ..)| *of == glyph)?;
    Some((name, std::str::from_utf8(svg).expect("an icon is text")))
}

// GPUI Component supplies its own names for menu marks, disclosure arrows
// and the input clear button. The editor uses the same disclosure paths,
// and the sign of text that repeats.
const COMPONENT_ICONS: &[(&str, &str)] = &[
    ("icons/chevron-down.svg", regular::CHEVRON_DOWN),
    ("icons/chevron-left.svg", regular::CHEVRON_LEFT),
    ("icons/chevron-right.svg", regular::CHEVRON_RIGHT),
    ("icons/close.svg", regular::DISMISS),
    ("icons/repeat.svg", regular::ARROW_REPEAT_ALL),
    // Over the button that listens.
    ("icons/square.svg", regular::STOP),
];

pub fn is_color_icon(path: &str) -> bool {
    COLOR_ICONS.iter().any(|(name, _)| *name == path)
}

/// The bytes of a library icon, including GPUI Component's own names.
pub fn load(path: &str) -> Option<Cow<'static, [u8]>> {
    let path = COMPONENT_ICONS
        .iter()
        .find(|(name, _)| *name == path)
        .map_or(path, |(_, regular)| regular);
    COLOR_ICONS
        .iter()
        .chain(REGULAR_ICONS)
        .chain(OUTLINE_ICONS)
        .map(|(name, bytes)| (*name, *bytes))
        .chain(RIBBON_ICONS.iter().map(|(_, name, bytes)| (*name, *bytes)))
        .find(|(name, _)| *name == path)
        .map(|(_, bytes)| Cow::Borrowed(bytes))
}

/// Library icon paths that start with `path`.
pub fn list(path: &str) -> impl Iterator<Item = SharedString> + '_ {
    COLOR_ICONS
        .iter()
        .chain(REGULAR_ICONS)
        .chain(OUTLINE_ICONS)
        .map(|(name, _)| *name)
        .chain(RIBBON_ICONS.iter().map(|(_, name, _)| *name))
        .chain(COMPONENT_ICONS.iter().map(|(name, _)| *name))
        .filter(move |name| name.starts_with(path))
        .map(SharedString::from)
}
