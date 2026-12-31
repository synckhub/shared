//! Asks the macOS accessibility adapter what assistive apps would ask it.
//! Each check fails on the published `accesskit_macos`; the reasons for our
//! patch are in `vendor/accesskit/README.md`. AppKit needs the main thread, so
//! this test has its own `main`.

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    macos::run();
    println!("macOS accessibility adapter: ok");
}

#[cfg(target_os = "macos")]
mod macos {
    use std::{cell::RefCell, rc::Rc};

    use accesskit_macos::Adapter;
    use gpui_kit::accesskit::{
        Action, ActionData, ActionHandler, ActionRequest, ActivationHandler, Node, NodeId, Role,
        TextDirection, TextPosition, TextSelection, Tree, TreeId, TreeUpdate,
    };
    use objc2_05::{
        msg_send, msg_send_id,
        rc::{Id, autoreleasepool},
        runtime::Sel,
        sel,
    };
    use objc2_app_kit_02::{NSApplication, NSView};
    use objc2_foundation_02::{
        MainThreadMarker, NSArray, NSNumber, NSObject, NSRange, NSString, ns_string,
    };

    const WINDOW: NodeId = NodeId(1);
    const HEADING: NodeId = NodeId(10);
    const EDITOR: NodeId = NodeId(20);
    const PDF_PAGE: NodeId = NodeId(30);
    const FOLDER: NodeId = NodeId(40);
    const TABLE: NodeId = NodeId(50);

    type Request = (Action, NodeId, Option<ActionData>);

    #[derive(Clone, Default)]
    struct Requests(Rc<RefCell<Vec<Request>>>);

    impl Requests {
        fn take(&self) -> Vec<Request> {
            self.0.take()
        }
    }

    impl ActionHandler for Requests {
        fn do_action(&mut self, request: ActionRequest) {
            self.0
                .borrow_mut()
                .push((request.action, request.target_node, request.data));
        }
    }

    struct Document;

    impl ActivationHandler for Document {
        fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
            let mut nodes = Vec::new();
            let mut window = Node::new(Role::Window);
            window.set_children(vec![HEADING, EDITOR, PDF_PAGE, FOLDER, TABLE]);
            nodes.push((WINDOW, window));

            let mut heading = Node::new(Role::Heading);
            heading.set_label("Completion");
            heading.set_level(3);
            nodes.push((HEADING, heading));

            let mut editor = Node::new(Role::MultilineTextInput);
            editor.add_action(Action::ReplaceSelectedText);
            editor.add_action(Action::SetValue);
            text(EDITOR, editor, &mut nodes);
            let mut page = Node::new(Role::Document);
            page.set_read_only();
            text(PDF_PAGE, page, &mut nodes);

            let mut folder = Node::new(Role::TreeItem);
            folder.set_label("Contracts");
            folder.set_level(2);
            folder.set_expanded(true);
            folder.add_action(Action::Expand);
            folder.add_action(Action::Collapse);
            nodes.push((FOLDER, folder));

            let mut table = Node::new(Role::Table);
            table.set_row_count(2);
            table.set_column_count(2);
            table.set_children(vec![NodeId(60), NodeId(70)]);
            nodes.push((TABLE, table));
            for (row, id) in [60, 70].into_iter().enumerate() {
                let cells = [NodeId(id + 1), NodeId(id + 2)];
                let mut node = Node::new(Role::Row);
                node.set_row_index(row);
                node.set_children(cells.to_vec());
                nodes.push((NodeId(id), node));
                for (column, cell) in cells.into_iter().enumerate() {
                    let mut node = Node::new(if row == 0 {
                        Role::ColumnHeader
                    } else {
                        Role::Cell
                    });
                    node.set_label(format!("row {row} column {column}"));
                    node.set_row_index(row);
                    node.set_column_index(column);
                    nodes.push((cell, node));
                }
            }
            Some(TreeUpdate {
                nodes,
                tree: Some(Tree::new(WINDOW)),
                tree_id: TreeId::ROOT,
                focus: EDITOR,
            })
        }
    }

    fn text(id: NodeId, mut node: Node, nodes: &mut Vec<(NodeId, Node)>) {
        let run_id = NodeId(id.0 + 1);
        let caret = TextPosition {
            node: run_id,
            character_index: 0,
        };
        node.set_children(vec![run_id]);
        node.set_text_selection(TextSelection {
            anchor: caret,
            focus: caret,
        });
        let mut run = Node::new(Role::TextRun);
        run.set_value("word");
        run.set_text_direction(TextDirection::LeftToRight);
        run.set_character_lengths([1; 4]);
        run.set_character_positions([0., 8., 16., 24.]);
        run.set_character_widths([8.; 4]);
        run.set_word_starts([0]);
        nodes.extend([(id, node), (run_id, run)]);
    }

    fn children(node: &NSObject) -> Vec<Id<NSObject>> {
        let children: Id<NSArray<NSObject>> = unsafe { msg_send_id![node, accessibilityChildren] };
        children.to_vec_retained()
    }

    fn role(node: &NSObject) -> String {
        let role: Id<NSString> = unsafe { msg_send_id![node, accessibilityRole] };
        role.to_string()
    }

    fn allowed(node: &NSObject, selector: Sel) -> bool {
        unsafe { msg_send![node, isAccessibilitySelectorAllowed: selector] }
    }

    pub fn run() {
        autoreleasepool(|_| {
            let thread = MainThreadMarker::new().expect("AppKit needs the main thread");
            let _application = NSApplication::sharedApplication(thread);
            let view = unsafe { NSView::new(thread) };
            let requests = Requests::default();
            let mut adapter =
                unsafe { Adapter::new(Id::as_ptr(&view) as *mut _, true, requests.clone()) };
            let roots: Id<NSArray<NSObject>> =
                unsafe { Id::retain(adapter.view_children(&mut Document).cast()) }.unwrap();
            let window = roots.to_vec_retained().remove(0);
            let nodes = children(&window);
            let [heading, editor, page, folder, table] = &nodes[..] else {
                panic!("expected five nodes, found {}", nodes.len());
            };
            heading_has_a_level(heading);
            inserted_text_reaches_the_editor(editor, &requests);
            pdf_text_is_read_only(page, editor, &requests);
            folder_reports_its_state(folder, &requests);
            table_has_rows_and_headers(table);
        });
    }

    fn heading_has_a_level(heading: &NSObject) {
        assert_eq!(role(heading), "AXHeading");
        let level: Option<Id<NSNumber>> = unsafe { msg_send_id![heading, accessibilityValue] };
        assert_eq!(level.expect("heading level").as_i64(), 3);
    }

    fn inserted_text_reaches_the_editor(editor: &NSObject, requests: &Requests) {
        assert!(allowed(editor, sel!(setAccessibilitySelectedText:)));
        let _: () =
            unsafe { msg_send![editor, setAccessibilitySelectedText: ns_string!("dictated")] };
        assert_eq!(
            requests.take(),
            [(
                Action::ReplaceSelectedText,
                EDITOR,
                Some(ActionData::Value("dictated".into()))
            )]
        );
    }

    fn pdf_text_is_read_only(page: &NSObject, editor: &NSObject, requests: &Requests) {
        let writable = |node: &NSObject| -> bool {
            unsafe { msg_send![node, respondsToSelector: sel!(setAccessibilityValue:)] }
        };
        assert!(writable(editor));
        assert!(!writable(page));
        let _: () = unsafe { msg_send![page, setAccessibilityValue: ns_string!("overwrite")] };
        assert_eq!(requests.take(), []);
    }

    fn folder_reports_its_state(folder: &NSObject, requests: &Requests) {
        assert!(allowed(folder, sel!(isAccessibilityExpanded)));
        assert!(allowed(folder, sel!(accessibilityDisclosureLevel)));
        let expanded: bool = unsafe { msg_send![folder, isAccessibilityExpanded] };
        let disclosed: bool = unsafe { msg_send![folder, isAccessibilityDisclosed] };
        let depth: isize = unsafe { msg_send![folder, accessibilityDisclosureLevel] };
        assert_eq!((expanded, disclosed, depth), (true, true, 1));
        let _: () = unsafe { msg_send![folder, setAccessibilityDisclosed: false] };
        assert_eq!(requests.take(), [(Action::Collapse, FOLDER, None)]);
    }

    fn table_has_rows_and_headers(table: &NSObject) {
        assert!(allowed(table, sel!(accessibilityRows)));
        let rows: Option<Id<NSArray<NSObject>>> = unsafe { msg_send_id![table, accessibilityRows] };
        let rows = rows.expect("table rows").to_vec_retained();
        let row_count: isize = unsafe { msg_send![table, accessibilityRowCount] };
        let column_count: isize = unsafe { msg_send![table, accessibilityColumnCount] };
        assert_eq!((rows.len(), row_count, column_count), (2, 2, 2));

        let cell = &children(&rows[1])[1];
        let row: NSRange = unsafe { msg_send![cell, accessibilityRowIndexRange] };
        let column: NSRange = unsafe { msg_send![cell, accessibilityColumnIndexRange] };
        assert_eq!((row, column), (NSRange::new(1, 1), NSRange::new(1, 1)));
        let headers: Option<Id<NSArray<NSObject>>> =
            unsafe { msg_send_id![cell, accessibilityColumnHeaderUIElements] };
        let headers = headers.expect("column headers").to_vec_retained();
        assert_eq!(headers, [children(&rows[0])[1].clone()]);
    }
}
