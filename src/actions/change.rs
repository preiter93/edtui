//! Change actions.
//!
//! A "change" is a delete that leaves the editor in insert mode. Each change
//! command delegates to the corresponding delete primitive and then switches to
//! insert mode, mirroring Vim's `c` operator.

use super::delete::{
    delete_selection, DeleteBigWordEnd, DeleteFindForward, DeleteTillForward, DeleteWordEnd,
};
use super::motion::find_char_forward;
use super::select::{DeleteInnerBetween, DeleteInnerBigWord, DeleteInnerWord};
use super::Execute;
use crate::clipboard::ClipboardTrait;
use crate::{EditorMode, EditorState};
use jagged::{index::RowIndex, Index2};

/// Changes from the cursor to the end of the current word: deletes it and
/// enters insert mode (Vim `cw`).
#[derive(Clone, Debug, Copy)]
pub struct ChangeWord(pub usize);

impl Execute for ChangeWord {
    fn execute(&mut self, state: &mut EditorState) {
        DeleteWordEnd(self.0).execute(state);
        state.mode = EditorMode::Insert;
    }

    fn is_repeatable(&self) -> bool {
        true
    }
}

/// Changes from the cursor to the end of the current WORD: deletes it and
/// enters insert mode (Vim `cW`).
#[derive(Clone, Debug, Copy)]
pub struct ChangeBigWord(pub usize);

impl Execute for ChangeBigWord {
    fn execute(&mut self, state: &mut EditorState) {
        DeleteBigWordEnd(self.0).execute(state);
        state.mode = EditorMode::Insert;
    }

    fn is_repeatable(&self) -> bool {
        true
    }
}

/// Changes the inner word under the cursor: deletes it and enters insert mode.
/// This is the `ciw` primitive.
#[derive(Clone, Debug, Copy)]
pub struct ChangeInnerWord;

impl Execute for ChangeInnerWord {
    fn execute(&mut self, state: &mut EditorState) {
        DeleteInnerWord.execute(state);
        state.mode = EditorMode::Insert;
    }

    fn is_repeatable(&self) -> bool {
        true
    }
}

/// Changes from the cursor up to and including the next occurrence of a
/// character on the line: deletes it and enters insert mode (Vim `cf<char>`).
/// Does nothing if the character is not found.
///
/// The target is `None` until the key handler supplies the next keystroke via
/// [`Execute::char_arg`].
#[derive(Clone, Debug, Copy)]
pub struct ChangeFindForward(pub Option<char>);

impl Execute for ChangeFindForward {
    fn execute(&mut self, state: &mut EditorState) {
        let Some(target) = self.0 else {
            return;
        };
        if find_char_forward(state, target).is_none() {
            return;
        }
        DeleteFindForward(self.0).execute(state);
        state.mode = EditorMode::Insert;
    }

    fn is_repeatable(&self) -> bool {
        true
    }

    fn char_arg(&mut self) -> Option<&mut Option<char>> {
        Some(&mut self.0)
    }
}

/// Changes from the cursor up to (but not including) the next occurrence of a
/// character on the line: deletes it and enters insert mode (Vim `ct<char>`).
/// Does nothing if the character is not found.
///
/// The target is `None` until the key handler supplies the next keystroke via
/// [`Execute::char_arg`].
#[derive(Clone, Debug, Copy)]
pub struct ChangeTillForward(pub Option<char>);

impl Execute for ChangeTillForward {
    fn execute(&mut self, state: &mut EditorState) {
        let Some(target) = self.0 else {
            return;
        };
        if find_char_forward(state, target).is_none() {
            return;
        }
        DeleteTillForward(self.0).execute(state);
        state.mode = EditorMode::Insert;
    }

    fn is_repeatable(&self) -> bool {
        true
    }

    fn char_arg(&mut self) -> Option<&mut Option<char>> {
        Some(&mut self.0)
    }
}

/// Changes the inner WORD under the cursor: deletes it and enters insert mode.
/// This is the `ciW` primitive.
#[derive(Clone, Debug, Copy)]
pub struct ChangeInnerBigWord;

impl Execute for ChangeInnerBigWord {
    fn execute(&mut self, state: &mut EditorState) {
        DeleteInnerBigWord.execute(state);
        state.mode = EditorMode::Insert;
    }

    fn is_repeatable(&self) -> bool {
        true
    }
}

/// Changes the text between the given delimiters: deletes the inner content and
/// enters insert mode. This is the `ci<delim>` primitive.
#[derive(Clone, Debug, Copy)]
pub struct ChangeInnerBetween {
    opening: char,
    closing: char,
}

impl ChangeInnerBetween {
    #[must_use]
    pub fn new(opening: char, closing: char) -> Self {
        Self { opening, closing }
    }
}

impl Execute for ChangeInnerBetween {
    fn execute(&mut self, state: &mut EditorState) {
        DeleteInnerBetween::new(self.opening, self.closing).execute(state);
        state.mode = EditorMode::Insert;
    }

    fn is_repeatable(&self) -> bool {
        true
    }
}

/// Changes the current selection: deletes it and enters insert mode.
#[derive(Clone, Debug, Copy)]
pub struct ChangeSelection;

impl Execute for ChangeSelection {
    fn execute(&mut self, state: &mut EditorState) {
        if let Some(selection) = state.selection.take() {
            state.capture();
            let deleted = delete_selection(state, &selection);
            state.clip.set_text(deleted.into());
            if selection.line_mode {
                let row = selection.start().row;
                state.lines.insert(RowIndex::new(row), vec![]);
                state.cursor = Index2::new(row, 0);
            }
        }
    }

    fn is_repeatable(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::selection::Selection;
    use crate::Lines;

    #[test]
    fn test_change_line_selection() {
        // given
        let mut state = EditorState::new(Lines::from("first\nsecond\nthird"));
        state.mode = EditorMode::Insert;
        let selection = Selection::new(Index2::new(0, 0), Index2::new(1, 0)).line_mode();
        state.selection = Some(selection);

        // when
        ChangeSelection.execute(&mut state);

        // then
        assert_eq!(state.lines, Lines::from("\nthird"));
        assert_eq!(state.cursor, Index2::new(0, 0));
    }

    #[test]
    fn test_change_line_selection_of_trailing_lines() {
        // given
        let mut state = EditorState::new(Lines::from("first\nsecond\nthird"));
        state.mode = EditorMode::Insert;
        let selection = Selection::new(Index2::new(1, 0), Index2::new(2, 0)).line_mode();
        state.selection = Some(selection);

        // when
        ChangeSelection.execute(&mut state);

        // then
        assert_eq!(state.lines, Lines::from("first\n"));
        assert_eq!(state.cursor, Index2::new(1, 0));
    }

    #[test]
    fn test_change_word_enters_insert_mode() {
        let mut state = EditorState::new(Lines::from("Hello World"));
        state.cursor = Index2::new(0, 0);

        ChangeWord(1).execute(&mut state);
        assert_eq!(state.lines.to_string(), " World");
        assert_eq!(state.cursor, Index2::new(0, 0));
        assert_eq!(state.mode, EditorMode::Insert);
    }

    #[test]
    fn test_change_big_word_enters_insert_mode() {
        let mut state = EditorState::new(Lines::from("foo.bar baz"));
        state.cursor = Index2::new(0, 0);

        ChangeBigWord(1).execute(&mut state);
        // `cW` changes the whole WORD but keeps the trailing whitespace.
        assert_eq!(state.lines.to_string(), " baz");
        assert_eq!(state.mode, EditorMode::Insert);
    }

    #[test]
    fn test_change_inner_word() {
        let mut state = EditorState::new(Lines::from("Hello World"));
        state.cursor = Index2::new(0, 1);

        ChangeInnerWord.execute(&mut state);

        assert_eq!(state.lines.to_string(), " World");
        assert_eq!(state.cursor, Index2::new(0, 0));
        assert_eq!(state.mode, EditorMode::Insert);
    }

    #[test]
    fn test_change_inner_word_with_punctuation() {
        let mut state = EditorState::new(Lines::from("foo.bar baz"));
        state.cursor = Index2::new(0, 0);

        ChangeInnerWord.execute(&mut state);

        assert_eq!(state.lines.to_string(), ".bar baz");
        assert_eq!(state.cursor, Index2::new(0, 0));
    }

    #[test]
    fn test_change_inner_big_word() {
        let mut state = EditorState::new(Lines::from("foo.bar baz"));
        state.cursor = Index2::new(0, 1);

        ChangeInnerBigWord.execute(&mut state);

        assert_eq!(state.lines.to_string(), " baz");
        assert_eq!(state.cursor, Index2::new(0, 0));
    }

    #[test]
    fn test_change_inner_big_word_on_punctuation() {
        let mut state = EditorState::new(Lines::from("foo.bar baz"));
        state.cursor = Index2::new(0, 3);

        ChangeInnerBigWord.execute(&mut state);

        assert_eq!(state.lines.to_string(), " baz");
        assert_eq!(state.cursor, Index2::new(0, 0));
    }

    #[test]
    fn test_change_inner_between_enters_insert_mode() {
        let mut state = EditorState::new(Lines::from("\"Hello\" World"));
        state.cursor = Index2::new(0, 1);

        ChangeInnerBetween::new('"', '"').execute(&mut state);

        assert_eq!(state.lines.to_string(), "\"\" World");
        assert_eq!(state.cursor, Index2::new(0, 1));
        assert_eq!(state.mode, EditorMode::Insert);
    }
}
