//! Where the words go in a text that the person goes on writing in.
use std::{mem, ops::Range};

/// What to change in the text, and the selection after it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub range: Range<usize>,
    pub text: String,
    pub selection: Range<usize>,
    /// The first words of a part, which go where the person would type.
    pub is_first: bool,
}

/// What is said goes where the caret is. When the person types or moves the caret,
/// what was said until then stays there, also its last words, which may still be on
/// their way. What is said next goes to the new place.
pub struct Places {
    text: String,
    selection: Range<usize>,
    /// One for each part of what is said. The last one is being spoken.
    parts: Vec<Part>,
}

#[derive(Default)]
struct Part {
    /// None until its first words.
    range: Option<Range<usize>>,
    /// What the words took the place of.
    before: String,
    /// The words that are there as they were heard.
    words: String,
    /// What the text put around its first words by itself, such as marks.
    around: [String; 2],
    /// The person wrote in them, so only later ones are added.
    is_touched: bool,
    /// The person went on with the sentence by hand.
    is_open: bool,
    /// See [`Places::set_terse`].
    is_terse: bool,
}

impl Places {
    pub fn new(text: &str, selection: Range<usize>) -> Self {
        Self {
            text: text.to_owned(),
            selection,
            parts: vec![Part::default()],
        }
    }

    /// Whether what is being said is a short entry, such as a cell of a sheet. Engines
    /// end everything with a stop, which only sentences have.
    pub fn set_terse(&mut self, is_terse: bool) {
        self.parts.last_mut().unwrap().is_terse = is_terse;
    }

    /// This is what the text and the selection are now. True if somebody else than
    /// [Self::write] changed them, so that what is said from now on is another part:
    /// the caller tells the [Speaker](crate::Speaker).
    pub fn look(&mut self, text: &str, selection: Range<usize>) -> bool {
        let part = self.parts.last_mut().unwrap();
        let is_parted = if text == self.text {
            let end = part.range.as_ref().map(|range| range.end);
            end.is_some_and(|end| selection != (end..end))
        } else {
            let (old, new) = difference(&self.text, text);
            let is_line = text[new.clone()].contains('\n');
            if part.range.is_none() && is_line {
                // Its words may be on their way, and were said before the new line.
                let range = match self.selection.end <= old.start {
                    true => self.selection.clone(),
                    false => old.start..old.start,
                };
                self.text[range.clone()].clone_into(&mut part.before);
                part.range = Some(range);
            }
            part.is_open = !is_line && part.range.as_ref().is_some_and(|r| r.end == old.start);
            let is_parted = part.range.is_some();
            self.text = text.to_owned();
            self.shift(&old, new.len(), None);
            is_parted
        };
        self.selection = selection;
        if is_parted {
            self.parts.push(Part::default());
        }
        is_parted
    }

    /// Somebody else changed the text into this, such as in a shared one, and the person
    /// goes on where they were. Each edit is the place in the old text and in the new
    /// one, from the first to the last.
    pub fn follow(&mut self, edits: &[(Range<usize>, Range<usize>)], text: &str) {
        let mut followed = self.text.clone();
        for (old, new) in edits.iter().rev() {
            let (Some(_), Some(new)) = (followed.get(old.clone()), text.get(new.clone())) else {
                return;
            };
            followed.replace_range(old.clone(), new);
        }
        // Otherwise the person changed it too, and `look` finds out.
        if followed != text {
            return;
        }
        self.text = followed;
        for (old, new) in edits.iter().rev() {
            self.shift(old, new.len(), None);
            self.selection = moved(&self.selection, old, new.len());
        }
    }

    /// This is what the text and the selection are after an [Edit]. A text that is more
    /// than its words, such as one with marks, may take the first ones in its own way.
    pub fn settle(&mut self, text: &str, selection: Range<usize>) {
        self.selection = selection;
        if text == self.text {
            return;
        }
        let assumed = mem::replace(&mut self.text, text.to_owned());
        let Some(part) = self
            .parts
            .iter_mut()
            .rev()
            .find(|part| part.range.is_some())
        else {
            return;
        };
        let range = part.range.clone().unwrap();
        let old = [&assumed[..range.start], &part.before, &assumed[range.end..]].concat();
        let (was, is) = difference(&old, text);
        let there = text[is.clone()].find(&part.words);
        let words = there.map(|at| is.start + at..is.start + at + part.words.len());
        // Without them, what follows is added there.
        part.is_touched |= words.is_none();
        let words = words.unwrap_or(is.end..is.end);
        old[was].clone_into(&mut part.before);
        part.around = [&text[is.start..words.start], &text[words.end..is.end]].map(str::to_owned);
        part.range = Some(words);
    }

    /// Everything that was heard, with a line for each part.
    pub fn write(&mut self, heard: &str) -> Option<Edit> {
        let index = heard.matches('\n').count().min(self.parts.len() - 1);
        let mut words = heard.rsplit('\n').next().unwrap_or_default();
        let part = &mut self.parts[index];
        if part.is_open {
            words = words.trim_end_matches(['.', '…']);
        }
        if part.is_terse {
            words = without_stop(words);
        }
        if words == part.words || words.is_empty() && part.range.is_none() {
            return None;
        }
        let range = match &part.range {
            Some(range) if part.is_touched => range.end..range.end,
            Some(range) => range.clone(),
            None => {
                self.text[self.selection.clone()].clone_into(&mut part.before);
                self.selection.clone()
            }
        };
        let is_touched = part.is_touched;
        let is_first = part.range.is_none();
        let new = if is_touched {
            rest(&part.words, words)
        } else {
            words
        };
        words.clone_into(&mut part.words);
        if is_touched && new.is_empty() {
            return None;
        }
        let new = apart(&self.text[..range.start], new, &self.text[range.end..]);
        let start = if is_touched {
            part.range.as_ref().unwrap().start
        } else {
            range.start
        };
        part.range = Some(start..range.start + new.len());
        self.shift(&range, new.len(), Some(index));
        self.text.replace_range(range.clone(), &new);
        let end = range.start + new.len();
        self.selection = match index + 1 == self.parts.len() {
            true => end..end,
            false => moved(&self.selection, &range, new.len()),
        };
        Some(Edit {
            range,
            text: new,
            selection: self.selection.clone(),
            is_first,
        })
    }

    /// Takes away what was said, also the lines between, and brings back what it took
    /// the place of. What the person wrote stays.
    pub fn take_back(mut self) -> Vec<Edit> {
        let mut said: Vec<(Range<usize>, String)> = Vec::new();
        let mut parts = mem::take(&mut self.parts);
        parts.retain(|part| part.range.is_some());
        parts.sort_by_key(|part| {
            part.range
                .clone()
                .map(|range| (range.start, usize::MAX - range.end))
        });
        for part in parts {
            let mut range = part.range.unwrap();
            let [left, right] = part.around;
            if self.text[..range.start].ends_with(&left)
                && self.text[range.end..].starts_with(&right)
            {
                range = range.start - left.len()..range.end + right.len();
            }
            if let Some((last, _)) = said.last() {
                if range.end <= last.end {
                    continue;
                }
                if self.text[last.end..range.start].trim().is_empty() {
                    range.start = last.end;
                }
            }
            said.push((range, part.before));
        }
        said.into_iter()
            .rev()
            .filter(|(range, before)| self.text[range.clone()] != **before)
            .map(|(range, text)| {
                self.selection = moved(&self.selection, &range, text.len());
                Edit {
                    range,
                    text,
                    selection: self.selection.clone(),
                    is_first: false,
                }
            })
            .collect()
    }

    /// The text at `old` is `new` bytes long now.
    fn shift(&mut self, old: &Range<usize>, new: usize, except: Option<usize>) {
        for (index, part) in self.parts.iter_mut().enumerate() {
            let Some(range) = part.range.as_mut().filter(|_| Some(index) != except) else {
                continue;
            };
            let after = old.start + new;
            if old.start >= range.end {
            } else if old.end <= range.start {
                *range = range.start - old.len() + new..range.end - old.len() + new;
            } else {
                part.is_touched = true;
                *range = match (old.start < range.start, old.end > range.end) {
                    (false, false) => range.start..range.end - old.len() + new,
                    (false, true) => range.start..old.start,
                    (true, false) => after..after + range.end - old.end,
                    (true, true) => after..after,
                };
            }
        }
    }
}

/// Where the selection is once the text at `old` is `new` bytes long.
fn moved(selection: &Range<usize>, old: &Range<usize>, new: usize) -> Range<usize> {
    let moved = |at: usize| match at >= old.end && at > old.start {
        true => at - old.len() + new,
        false => at.min(old.start + new),
    };
    moved(selection.start)..moved(selection.end)
}

/// Where the texts differ, in the old one and in the new one.
pub fn difference(old: &str, new: &str) -> (Range<usize>, Range<usize>) {
    let same = |pairs: &mut dyn Iterator<Item = (char, char)>| -> usize {
        pairs
            .take_while(|(a, b)| a == b)
            .map(|(a, _)| a.len_utf8())
            .sum()
    };
    let start = same(&mut old.chars().zip(new.chars()));
    let end = same(&mut old[start..].chars().rev().zip(new[start..].chars().rev()));
    (start..old.len() - end, start..new.len() - end)
}

/// `Rent for May.` has no stop in a short entry. More than one sentence keeps it.
fn without_stop(words: &str) -> &str {
    let entry = words.trim_end_matches(['.', '。']);
    let mut each = entry.split_whitespace().rev().skip(1);
    // `Mr. Smith` is one.
    let is_end =
        |word: &str| word.ends_with(['.', '!', '?']) && !word.starts_with(char::is_uppercase);
    let has_sentences = each.any(is_end) || entry.contains(['。', '！', '？']);
    if has_sentences { words } else { entry }
}

/// The words after as many as there were.
fn rest<'a>(before: &str, words: &'a str) -> &'a str {
    let count = before.split_whitespace().count();
    let mut starts = words.char_indices().filter(|&(at, one)| {
        !one.is_whitespace()
            && words[..at]
                .chars()
                .next_back()
                .is_none_or(char::is_whitespace)
    });
    starts.nth(count).map_or("", |(at, _)| &words[at..])
}

/// With a space where the words would touch others. Chinese and Japanese have none.
fn apart(before: &str, words: &str, after: &str) -> String {
    let is_letter = |one: char| one.is_alphanumeric() && !('\u{2e80}'..='\u{9fff}').contains(&one);
    let ends = |one: char| is_letter(one) || ".,;:!?)".contains(one);
    let (first, last) = (words.chars().next(), words.chars().next_back());
    let left = before.chars().next_back().is_some_and(ends) && first.is_some_and(is_letter);
    let starts = |one: char| is_letter(one) || "@(".contains(one);
    let right = after.chars().next().is_some_and(starts) && last.is_some_and(ends);
    let space = |is_needed| if is_needed { " " } else { "" };
    format!("{}{words}{}", space(left), space(right))
}

#[cfg(test)]
mod tests {
    use std::ops::Range;

    use super::Places;

    /// A field that someone speaks and types in.
    struct Field {
        text: String,
        selection: Range<usize>,
        places: Places,
        heard: String,
    }

    impl Field {
        /// The caret is at `|`, or the selection between two of them.
        fn new(text: &str) -> Self {
            let marks: Vec<_> = text.match_indices('|').map(|(at, _)| at).collect();
            let text = text.replace('|', "");
            let selection = marks[0]..marks.get(1).map_or(marks[0], |at| at - 1);
            let places = Places::new(&text, selection.clone());
            Self {
                text,
                selection,
                places,
                heard: String::new(),
            }
        }

        /// The words of the part that is told now, as they are understood by then.
        fn say(&mut self, words: &str) -> &mut Self {
            let start = self.heard.rfind('\n').map_or(0, |at| at + 1);
            self.heard.replace_range(start.., words);
            if let Some(edit) = self.places.write(&self.heard) {
                self.text.replace_range(edit.range, &edit.text);
                self.selection = edit.selection;
            }
            assert!(!self.places.look(&self.text, self.selection.clone()));
            self
        }

        /// The part before is told to its end.
        fn parted(&mut self) -> &mut Self {
            self.heard.push('\n');
            self
        }

        /// Whether that makes another part.
        fn types(&mut self, text: &str) -> bool {
            self.text.replace_range(self.selection.clone(), text);
            let end = self.selection.start + text.len();
            self.selection = end..end;
            self.places.look(&self.text, end..end)
        }

        fn goes(&mut self, at: usize) -> bool {
            self.selection = at..at;
            self.places.look(&self.text, at..at)
        }

        fn holds(&self) -> String {
            let mut text = self.text.clone();
            text.insert(self.selection.end, '|');
            text
        }

        fn taken_back(mut self) -> String {
            for edit in self.places.take_back() {
                self.text.replace_range(edit.range, &edit.text);
            }
            self.text
        }
    }

    #[test]
    fn words_change_where_the_caret_is_as_they_are_understood() {
        let mut field = Field::new("Send it| today");
        field.say("to Mark").say("to Marta");
        assert_eq!(field.holds(), "Send it to Marta| today");
        assert_eq!(field.taken_back(), "Send it today");

        let mut field = Field::new("Send it |today|");
        field.say("mañana");
        assert_eq!(field.holds(), "Send it mañana|");
        assert_eq!(field.taken_back(), "Send it today");

        let mut field = Field::new("|@Ann (today)");
        field.say("Dear");
        assert_eq!(field.holds(), "Dear |@Ann (today)");
    }

    #[test]
    fn the_last_words_stay_before_a_new_line() {
        let mut field = Field::new("|");
        field.say("Send it before");
        assert!(field.types("\n"));
        assert!(field.types("\n"));
        field
            .say("Send it before Thursday.")
            .parted()
            .parted()
            .say("We need")
            .say("We need it.");
        assert_eq!(field.holds(), "Send it before Thursday.\n\nWe need it.|");
        assert_eq!(field.taken_back(), "");

        // Also when none of them was there yet.
        let mut field = Field::new("Hi,|");
        assert!(field.types("\n"));
        field.say("Marta").parted().say("Thanks");
        assert_eq!(field.holds(), "Hi, Marta\nThanks|");
    }

    #[test]
    fn typing_and_moving_the_caret_do_not_stop_it() {
        // By hand in the middle of a sentence, which does not end there.
        let mut field = Field::new("|");
        field.say("Send it to");
        assert!(field.types(" Ms"));
        assert!(!field.types(" Ng"));
        field.say("Send it to.").parted().say("before Thursday.");
        assert_eq!(field.holds(), "Send it to Ms Ng before Thursday.|");
        assert_eq!(field.taken_back(), " Ms Ng");

        // In what was said, which only grows by its last words.
        let mut field = Field::new("|");
        field.say("Send it to Mark");
        assert!(field.goes(14));
        field.types("ta");
        field.say("Send it to Mark today.").parted();
        assert_eq!(field.holds(), "Send it to Marta|k today.");
        field.goes(0);
        field.say("Please");
        assert_eq!(field.holds(), "Please |Send it to Martak today.");
        assert_eq!(field.taken_back(), "");
    }

    #[test]
    fn a_text_may_take_the_words_in_its_own_way() {
        // The words stand between marks that stay, as those that they take the place of.
        let mut places = Places::new("The **old** day", 4..11);
        let edit = places.write("new").unwrap();
        assert!(edit.is_first);
        places.settle("The **new** day", 9..9);
        let edit = places.write("newer").unwrap();
        assert_eq!(
            (edit.range, &*edit.text, edit.is_first),
            (6..9, "newer", false)
        );
        places.settle("The **newer** day", 11..11);
        assert!(!places.look("The **newer** day", 11..11));
        // Somebody else writes before them.
        places.follow(&[(0..3, 0..5)], "Every **newer** day");
        assert!(!places.look("Every **newer** day", 13..13));
        let [edit] = &places.take_back()[..] else {
            panic!("one edit");
        };
        assert_eq!((edit.range.clone(), &*edit.text), (8..13, "old"));

        // A line that the text begins for them goes with them.
        let mut places = Places::new("---", 3..3);
        places.write("Hello");
        places.settle("---\nHello", 9..9);
        let [edit] = &places.take_back()[..] else {
            panic!("one edit");
        };
        assert_eq!((edit.range.clone(), &*edit.text), (3..9, ""));
    }

    #[test]
    fn what_is_deleted_is_not_written_again() {
        let mut field = Field::new("|");
        field.say("Send it now");
        field.text.clear();
        assert!(field.goes(0));
        field.say("Send it now.").parted().say("Wait");
        assert_eq!(field.holds(), "Wait|");
    }

    #[test]
    fn a_short_entry_has_no_stop() {
        for (said, entry) in [
            ("Rent for May.", "Rent for May"),
            ("12.5.", "12.5"),
            ("Mr. Smith.", "Mr. Smith"),
            ("We paid. He left.", "We paid. He left."),
        ] {
            assert_eq!(super::without_stop(said), entry);
        }
    }

    #[test]
    fn late_words_take_the_place_of_what_was_selected() {
        let mut field = Field::new("|old|");
        field.places.look("old\n", 4..4);
        let edit = field.places.write("new").unwrap();
        assert_eq!((edit.range, edit.text.as_str()), (0..3, "new"));
    }
}
