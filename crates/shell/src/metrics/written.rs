//! Finds sizes written in the code of an interface, for the tests that keep all
//! of them in the metrics.
use std::{fs, path::Path};

use regex::Regex;

/// The places in the folder `source` with a size of their own.
pub fn sizes(source: &Path) -> Vec<String> {
    let size = Regex::new(
        r"(?x)
        \bpx\s*\(\s*[-+]?(?:\d|\.\d)
        | \.\s*(?:
            (?:p[xytrbles]?|m[xytrbles]?|gap(?:_[xy])?|(?:min_|max_)?[wh]|size
               |top|right|bottom|left|inset(?:_[xy])?|border(?:_[xytrbl])?)_(?:neg_)?\d[\dp]*
            | rounded_(?:(?:t|b|l|r|tl|tr|bl|br)_)?(?:none|full|sm|md|lg|(?:\d+)?xl)
            | text_(?:xs|sm|base|lg|(?:\d+)?xl)
        )\s*\(",
    )
    .unwrap();
    let mut found = Vec::new();
    search(source, source, &size, &mut found);
    found
}

fn search(root: &Path, directory: &Path, size: &Regex, all: &mut Vec<String>) {
    for entry in fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.file_name().unwrap() == "tests" {
            continue;
        }
        if path.is_dir() {
            search(root, &path, size, all);
            continue;
        }
        let relative = path.strip_prefix(root).unwrap();
        if path.extension().is_none_or(|extension| extension != "rs")
            || relative == Path::new("metrics.rs")
            || relative == Path::new("tests.rs")
        {
            continue;
        }
        let source = fs::read_to_string(&path).unwrap();
        for found in size.find_iter(&source) {
            let before = &source[..found.start()];
            let line_start = before.rfind('\n').map_or(0, |offset| offset + 1);
            let line = source[line_start..].lines().next().unwrap();
            all.push(format!(
                "{}:{}: {}",
                relative.display(),
                before.bytes().filter(|&byte| byte == b'\n').count() + 1,
                line.trim()
            ));
        }
    }
}

#[test]
fn the_shell_uses_metrics() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let sizes = sizes(&source);
    assert!(
        sizes.is_empty(),
        "Use metrics tokens for sizes of the shell:\n{}",
        sizes.join("\n")
    );
}
