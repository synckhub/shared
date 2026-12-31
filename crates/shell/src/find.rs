//! Looking for words as they are written, the same in every app.
use std::ops::Range;

use gpui_kit::SharedString;

pub mod panel;

/// What someone looks for.
#[derive(Clone, Default, PartialEq)]
pub struct Wanted {
    pub words: SharedString,
    pub match_case: bool,
    pub whole_words: bool,
}

impl Wanted {
    /// Nothing for no words.
    pub fn matcher(&self) -> Option<regex::Regex> {
        let is_some = !self.words.is_empty();
        is_some
            .then(|| matcher(&self.words, self.match_case, self.whole_words).ok())
            .flatten()
    }

    pub fn matches(&self, source: &str) -> Vec<Range<usize>> {
        self.matcher().map_or_else(Vec::new, |matcher| {
            let found = matcher.find_iter(source);
            found.map(|found| found.range()).collect()
        })
    }
}

/// How far one is in what was found.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Found {
    /// From one on, and zero for none.
    pub current: usize,
    pub total: usize,
    pub searching: bool,
}

/// Finds words as they are, by their whole length if `whole_word`.
pub fn matcher(
    query: &str,
    match_case: bool,
    whole_word: bool,
) -> Result<regex::Regex, regex::Error> {
    let literal = regex::escape(query);
    let pattern = if whole_word {
        format!(r"\b{{start-half}}{literal}\b{{end-half}}")
    } else {
        literal
    };
    regex::RegexBuilder::new(&pattern)
        .case_insensitive(!match_case)
        .build()
}
