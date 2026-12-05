//! Vim operators (`d`, `c`, `y`) applied to a motion or text object.

use super::{
    change::ChangeSelection,
    delete::delete_selection,
    motion::{big_word_class, word_class, Classify, MoveDown},
    Action, Execute,
};
use crate::{
    clipboard::ClipboardTrait, helper::skip_whitespace, state::selection::Selection, EditorMode,
    EditorState, Index2, Lines,
};

/// What an [`OperatorMotion`] does with the text it covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operator {
    /// Deletes the text (Vim `d`).
    Delete,
    /// Deletes the text and enters insert mode (Vim `c`).
    Change,
    /// Copies the text (Vim `y`).
    Yank,
}

/// Which text an operator covers when combined with a motion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotionKind {
    /// Up to, but not including, the position the motion moves to (`w`, `b`, `0`).
    Exclusive,
    /// Up to and including the position the motion moves to (`e`, `f`, `$`).
    Inclusive,
    /// The whole lines between the cursor and where the motion moves to (`j`, `G`).
    Linewise,
    /// The text the action selects (`iw`, `i(`).
    TextObject,
}

/// Applies an operator to the text covered by a motion or text object, as in
/// `dw`, `ci(` or `yj`.
///
/// # Example
///
/// ```
/// use edtui::{EditorState, Lines};
/// use edtui::actions::{MoveWordForward, Operator, OperatorMotion};
///
/// let mut state = EditorState::new(Lines::from("hello world"));
/// state.execute(OperatorMotion::new(Operator::Delete, MoveWordForward(1)));
/// assert_eq!(state.lines.to_string(), "world");
/// ```
#[derive(Clone, Debug)]
pub struct OperatorMotion {
    operator: Operator,
    target: Box<Action>,
}

impl OperatorMotion {
    #[must_use]
    pub fn new(operator: Operator, target: impl Into<Action>) -> Self {
        Self {
            operator,
            target: Box::new(target.into()),
        }
    }

    fn selection(&mut self, state: &mut EditorState) -> Option<Selection> {
        state.clamp_column();
        let kind = self.target.motion_kind(state)?;
        let keep_whitespace = self.operator == Operator::Change;

        match (kind, self.target.as_mut()) {
            (_, Action::MoveWordForward(motion)) => word_forward_selection(
                &state.lines,
                state.cursor,
                motion.0,
                word_class,
                keep_whitespace,
            ),
            (_, Action::MoveBigWordForward(motion)) => word_forward_selection(
                &state.lines,
                state.cursor,
                motion.0,
                big_word_class,
                keep_whitespace,
            ),
            (_, Action::MoveForward(motion)) => {
                characters_forward_selection(&state.lines, state.cursor, motion.0)
            }
            (MotionKind::TextObject, target) => {
                state.selection = None;
                target.execute(state);
                state.selection.take()
            }
            (kind, target) => {
                let start = state.cursor;
                target.execute(state);
                let end = std::mem::replace(&mut state.cursor, start);
                motion_selection(&state.lines, start, end, kind)
            }
        }
    }

    fn apply(&self, state: &mut EditorState, selection: Selection) {
        match self.operator {
            Operator::Delete => {
                state.capture();
                let deleted = delete_selection(state, &selection);
                state.clip.set_text(deleted.into());
            }
            Operator::Change => {
                state.mode = EditorMode::Insert;
                state.selection = Some(selection);
                ChangeSelection.execute(state);
            }
            Operator::Yank => {
                state
                    .clip
                    .set_text(selection.copy_from(&state.lines).into());
                state.cursor.row = selection.start().row;
                if !selection.line_mode {
                    state.cursor.col = selection.start().col;
                }
                state.clamp_column();
            }
        }
    }
}

impl Execute for OperatorMotion {
    fn execute(&mut self, state: &mut EditorState) {
        if let Some(selection) = self.selection(state) {
            self.apply(state, selection);
            return;
        }

        // An empty line has nothing to change, but `c` still starts inserting.
        let is_empty_line = state.lines.len_col(state.cursor.row).unwrap_or_default() == 0;
        let can_move = self.target.motion_kind(state).is_some();
        if self.operator == Operator::Change && is_empty_line && can_move {
            state.mode = EditorMode::Insert;
        }
    }

    fn is_repeatable(&self) -> bool {
        self.operator != Operator::Yank
    }

    fn char_arg(&mut self) -> Option<&mut Option<char>> {
        self.target.char_arg()
    }

    fn set_count(&mut self, count: usize) {
        self.target.set_count(count);
    }
}

/// The current line and the `count - 1` lines below it. This is the target
/// of `dd`, `cc` and `yy`.
#[derive(Clone, Copy, Debug)]
pub struct WholeLines(pub usize);

impl Execute for WholeLines {
    fn execute(&mut self, state: &mut EditorState) {
        MoveDown(self.0.saturating_sub(1)).execute(state);
    }

    fn motion_kind(&self, _: &EditorState) -> Option<MotionKind> {
        Some(MotionKind::Linewise)
    }

    fn set_count(&mut self, count: usize) {
        self.0 = count;
    }
}

/// Returns the position after the run of same-class characters at `start`,
/// and after the whitespace that follows if `skip_trailing_whitespace` is set.
/// Never leaves the line of `start`.
pub(crate) fn word_end(
    lines: &Lines,
    start: Index2,
    classify: Classify,
    skip_trailing_whitespace: bool,
) -> Index2 {
    let start_class = classify(lines.get(start));
    let mut end = start;
    for (ch, index) in lines.iter().from(start) {
        if index.row != start.row || classify(ch) != start_class {
            break;
        }
        end = index;
    }
    end.col += 1;

    if skip_trailing_whitespace {
        let len = lines.len_col(end.row).unwrap_or_default();
        while end.col < len && lines.get(end).is_some_and(char::is_ascii_whitespace) {
            end.col += 1;
        }
    }
    end
}

/// Under an operator, `w` stops at the end of the line instead of moving on to
/// the next one, and `cw` keeps the whitespace after the word like `ce`.
fn word_forward_selection(
    lines: &Lines,
    start: Index2,
    count: usize,
    classify: Classify,
    keep_whitespace: bool,
) -> Option<Selection> {
    let mut end = start;
    for i in 0..count {
        if i > 0 {
            let is_line_end = end.col >= lines.len_col(end.row).unwrap_or_default();
            if is_line_end && end.row + 1 >= lines.len() {
                break;
            }
            if is_line_end {
                end = Index2::new(end.row + 1, 0);
            }
            skip_whitespace(lines, &mut end);
        }
        end = word_end(lines, end, classify, !keep_whitespace);
    }

    // On an empty line `dw` deletes the line break, except on the last line,
    // and `cw` deletes nothing.
    let last = Index2::new(end.row, end.col - 1);
    let is_line_break = last.col >= lines.len_col(last.row).unwrap_or_default();
    if is_line_break && (keep_whitespace || last.row + 1 >= lines.len()) {
        return None;
    }
    Some(Selection::new(start, last))
}

/// Under an operator, `l` can reach the last character of the line.
fn characters_forward_selection(lines: &Lines, start: Index2, count: usize) -> Option<Selection> {
    let len = lines.len_col(start.row).unwrap_or_default();
    let end = (start.col + count).min(len);
    if end <= start.col {
        return None;
    }
    Some(Selection::new(start, Index2::new(start.row, end - 1)))
}

fn motion_selection(
    lines: &Lines,
    start: Index2,
    end: Index2,
    kind: MotionKind,
) -> Option<Selection> {
    let (from, to) = if end < start {
        (end, start)
    } else {
        (start, end)
    };

    match kind {
        MotionKind::Linewise => Some(line_selection(lines, from.row, to.row)),
        MotionKind::Inclusive => character_selection(lines, from, to),
        MotionKind::Exclusive if from == to => None,
        // An exclusive motion ending at the start of a line stops at the end
        // of the line above, and covers whole lines if it started at or before
        // the first non-blank character.
        MotionKind::Exclusive if to.col == 0 => {
            let row_above = to.row - 1;
            if from.col <= first_non_blank(lines, from.row) {
                return Some(line_selection(lines, from.row, row_above));
            }
            let last_col = lines.last_col_index(row_above);
            character_selection(lines, from, Index2::new(row_above, last_col))
        }
        MotionKind::Exclusive => character_selection(lines, from, Index2::new(to.row, to.col - 1)),
        MotionKind::TextObject => None,
    }
}

fn character_selection(lines: &Lines, from: Index2, to: Index2) -> Option<Selection> {
    let is_empty_line = lines.len_col(from.row).unwrap_or_default() == 0;
    if from.row == to.row && is_empty_line {
        return None;
    }
    Some(Selection::new(from, to))
}

fn line_selection(lines: &Lines, top: usize, bottom: usize) -> Selection {
    let end = Index2::new(bottom, lines.last_col_index(bottom));
    Selection::new(Index2::new(top, 0), end).line_mode()
}

fn first_non_blank(lines: &Lines, row: usize) -> usize {
    let mut index = Index2::new(row, 0);
    skip_whitespace(lines, &mut index);
    index.col
}
