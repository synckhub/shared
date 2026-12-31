//! Speaking into several short texts, one after the other, such as cells or the boxes of a
//! slide. The next words go where one is by then, and late ones to where they were said.
use std::{
    cell::{Cell, RefCell},
    ops::Range,
};

use gpui_kit::*;

use super::{Dictation, Edit, Text};

/// Stands between two of them. Nobody types it, and it ends a line.
const BETWEEN: &str = "\u{1f}\n";

/// The text where someone writes now.
pub struct Open {
    /// It stays the same if the text goes to another place.
    pub editor: EntityId,
    pub text: String,
    pub selection: Range<usize>,
}

pub trait Texts {
    /// Which one it is.
    type At: Copy + PartialEq + 'static;

    /// Where one is. It is not open while one could write in it and does not yet.
    fn here(&self, cx: &App) -> Option<(Self::At, Option<Open>)>;
    /// What one of them has, if it is still there.
    fn kept(&self, at: Self::At, cx: &App) -> Option<String>;
    fn focus(&self, window: &mut Window, cx: &mut App);
    fn follow(&self, window: &mut Window, cx: &mut Context<Dictation>) -> Subscription;
    fn is_composing(&self, cx: &App) -> bool;
    fn end_composing(&self, window: &mut Window, cx: &mut App);
    /// See [`Text::is_terse`].
    fn is_terse(&self, at: Self::At, cx: &App) -> bool;
    /// Someone wrote in it and went on, so that later words belong to that step.
    fn left(&self, at: Self::At, cx: &App);
    /// Words for the one where one is, which this opens. Whether it took them.
    fn write_here(&self, edit: Edit, window: &mut Window, cx: &mut App) -> bool;
    /// What those have now where nobody writes, in one step. It `goes_on` with the one in which
    /// the text was written.
    fn write_there(
        &self,
        texts: Vec<(Self::At, String)>,
        goes_on: bool,
        window: &mut Window,
        cx: &mut App,
    );
    /// The open one has this again, without what was said.
    fn take_back_here(&self, text: String, window: &mut Window, cx: &mut App);
}

/// One of them where someone was since they began to speak.
struct Visited<At> {
    at: At,
    /// What was written in it, as it was said or typed.
    text: String,
    /// What it had when nobody wrote in it the last time.
    kept: String,
    /// Someone writes in it now.
    editor: Option<EntityId>,
    /// Someone wrote in it before.
    was_open: bool,
    /// It has something else now, so that no more words go in it.
    is_closed: bool,
}

/// All of them as one text, in the order in which one came to them.
pub struct Several<T: Texts> {
    texts: T,
    visited: RefCell<Vec<Visited<T::At>>>,
    here: Cell<usize>,
}

impl<T: Texts> Several<T> {
    pub fn new(texts: T) -> Self {
        Self {
            texts,
            visited: RefCell::default(),
            here: Cell::default(),
        }
    }

    /// Looks where one is, and what they have now.
    fn look(&self, cx: &App) -> Option<Option<Open>> {
        let here = self.texts.here(cx);
        let open = here
            .as_ref()
            .and_then(|(at, open)| Some((*at, open.as_ref()?)));
        let mut visited = self.visited.borrow_mut();
        for one in visited.iter_mut().filter(|one| !one.is_closed) {
            if let Some((at, open)) = open
                && (one.editor == Some(open.editor) || one.at == at)
            {
                // Others may have moved it.
                one.at = at;
                one.editor = Some(open.editor);
                one.text.clone_from(&open.text);
                continue;
            }
            let Some(kept) = self.texts.kept(one.at, cx) else {
                one.is_closed = true;
                continue;
            };
            let is_as_it_was = kept == one.kept;
            one.is_closed = match one.editor.take() {
                // Its words were taken away.
                Some(_) if is_as_it_was => kept != one.text,
                Some(_) => {
                    self.texts.left(one.at, cx);
                    false
                }
                None => !is_as_it_was,
            };
            one.kept = kept;
        }
        let (at, open) = here?;
        let known = visited
            .iter()
            .rposition(|one| one.at == at && !one.is_closed);
        let index = match known {
            Some(index) => index,
            None => {
                let kept = self.texts.kept(at, cx)?;
                visited.push(Visited {
                    at,
                    text: open.as_ref().map_or(&kept, |open| &open.text).clone(),
                    kept,
                    editor: open.as_ref().map(|open| open.editor),
                    was_open: false,
                    is_closed: false,
                });
                visited.len() - 1
            }
        };
        visited[index].was_open |= open.is_some();
        self.here.set(index);
        Some(open)
    }

    fn start(visited: &[Visited<T::At>], index: usize) -> usize {
        let before = visited[..index].iter();
        before.map(|one| one.text.len() + BETWEEN.len()).sum()
    }

    /// The one that has this part of the text, and where in it.
    fn place(visited: &[Visited<T::At>], range: &Range<usize>) -> (usize, Range<usize>) {
        let index = (0..visited.len())
            .rfind(|&index| Self::start(visited, index) <= range.start)
            .expect("the first one starts the text");
        let start = Self::start(visited, index);
        (index, range.start - start..range.end - start)
    }

    fn write_there(
        &self,
        texts: Vec<(usize, String)>,
        goes_on: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        let open: Vec<_> = {
            let visited = self.visited.borrow();
            let open = texts.iter().filter(|(index, _)| !visited[*index].is_closed);
            open.map(|(index, text)| (visited[*index].at, text.clone()))
                .collect()
        };
        if !open.is_empty() {
            self.texts.write_there(open, goes_on, window, cx);
        }
        let mut visited = self.visited.borrow_mut();
        for (index, text) in texts {
            let one = &mut visited[index];
            one.text = text;
            match self.texts.kept(one.at, cx) {
                Some(kept) => one.kept = kept,
                None => one.is_closed = true,
            }
        }
    }
}

impl<T: Texts> Text for Several<T> {
    fn focus(&self, window: &mut Window, cx: &mut App) {
        self.texts.focus(window, cx);
    }

    fn follow(&self, window: &mut Window, cx: &mut Context<Dictation>) -> Subscription {
        self.texts.follow(window, cx)
    }

    fn text(&self, cx: &App) -> String {
        self.look(cx);
        let visited = self.visited.borrow();
        let texts: Vec<_> = visited.iter().map(|one| one.text.as_str()).collect();
        texts.join(BETWEEN)
    }

    /// What one says takes the place of all that is in a chosen one, as typing does. If it is
    /// chosen still after one wrote in it, the words go after the others.
    fn selection(&self, cx: &App) -> Range<usize> {
        let open = self.look(cx).flatten();
        let visited = self.visited.borrow();
        let Some(one) = visited.get(self.here.get()) else {
            return 0..0;
        };
        let start = Self::start(&visited, self.here.get());
        let end = one.text.len();
        let within = match open {
            Some(open) => open.selection,
            None if one.was_open => end..end,
            None => 0..end,
        };
        start + within.start..start + within.end
    }

    fn is_composing(&self, cx: &App) -> bool {
        self.texts.is_composing(cx)
    }

    fn end_composing(&self, window: &mut Window, cx: &mut App) {
        self.texts.end_composing(window, cx);
    }

    fn is_terse(&self, cx: &App) -> bool {
        self.look(cx);
        let visited = self.visited.borrow();
        let one = visited.get(self.here.get());
        one.is_some_and(|one| self.texts.is_terse(one.at, cx))
    }

    fn write(&self, mut edit: Edit, window: &mut Window, cx: &mut App) -> bool {
        let open = self.look(cx);
        let (index, text) = {
            let visited = self.visited.borrow();
            let (index, range) = Self::place(&visited, &edit.range);
            let start = Self::start(&visited, index);
            edit.range = range;
            let at = |at: usize| at.saturating_sub(start);
            edit.selection = at(edit.selection.start)..at(edit.selection.end);
            let mut text = visited[index].text.clone();
            text.replace_range(edit.range.clone(), &edit.text);
            (index, text)
        };
        let is_here = open.is_some_and(|open| open.is_some() || edit.is_first);
        if is_here && index == self.here.get() {
            return self.texts.write_here(edit, window, cx);
        }
        self.write_there(vec![(index, text)], true, window, cx);
        true
    }

    /// One undo brings back what was in those where one is no longer.
    fn take_back(&self, edits: Vec<Edit>, window: &mut Window, cx: &mut App) {
        let open = self.look(cx).flatten();
        let mut texts: Vec<Option<String>> = Vec::new();
        {
            let visited = self.visited.borrow();
            texts.resize(visited.len(), None);
            // From the last one to the first, so that the places stay right.
            for edit in &edits {
                let (index, range) = Self::place(&visited, &edit.range);
                let text = texts[index].get_or_insert_with(|| visited[index].text.clone());
                text.replace_range(range, &edit.text);
            }
        }
        let here = open.and_then(|_| texts[self.here.get()].take());
        if let Some(text) = here {
            self.texts.take_back_here(text, window, cx);
        }
        let texts = texts.into_iter().enumerate();
        let texts: Vec<_> = texts
            .filter_map(|(index, text)| Some((index, text?)))
            .collect();
        if !texts.is_empty() {
            self.write_there(texts, false, window, cx);
        }
    }
}
