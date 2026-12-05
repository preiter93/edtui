pub(crate) mod deprecated;
pub(crate) mod input;

use crate::actions::cpaste::PasteOverSelection;
use crate::actions::delete::{
    DeleteCharForward, DeleteToEndOfLine, DeleteToFirstCharOfLine, DeleteWordBackward,
    DeleteWordForward,
};
use crate::actions::motion::{
    MoveHalfPageDown, MovePageDown, MovePageUp, MoveToFirstRow, MoveToLastRow,
};
use crate::actions::search::StartSearch;
#[cfg(feature = "system-editor")]
use crate::actions::OpenSystemEditor;
use crate::actions::{
    Action, AppendCharToSearch, AppendNewline, Chainable, ChangeSelection, CopySelection,
    DeleteChar, DeleteSelection, Execute, FindFirst, FindForward, FindNext, FindPrevious,
    InsertChar, InsertNewline, JoinLineWithLineBelow, LineBreak, MoveBackward, MoveBigWordBackward,
    MoveBigWordForward, MoveBigWordForwardToEndOfWord, MoveDown, MoveForward, MoveHalfPageUp,
    MoveParagraphBackward, MoveParagraphForward, MoveToEndOfLine, MoveToFirst, MoveToLine,
    MoveToMatchinBracket, MoveToStartOfLine, MoveUp, MoveWordBackward, MoveWordForward,
    MoveWordForwardToEndOfWord, Operator, OperatorMotion, Paste, PasteBefore, Redo, RemoveChar,
    RemoveCharFromSearch, RepeatLastChange, SelectCurrentSearch, SelectInnerBetween,
    SelectInnerBigWord, SelectInnerWord, SelectLine, StopSearch, SwitchMode, TillForward, Undo,
    WholeLines,
};
use crate::events::KeyInput;
use crate::{EditorMode, EditorState};
use crossterm::event::KeyCode;
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub struct KeyEventHandler {
    lookup: Vec<KeyInput>,
    register: HashMap<KeyEventRegister, Action>,
    capture_on_insert: bool,
    /// An action awaiting a character argument (e.g. `f`/`t`/`df`/`dt`). The
    /// next keystroke is fed to it via [`Execute::char_arg`].
    pending_char: Option<Action>,
    /// The count typed so far, e.g. the `3` in `3j`.
    count: Count,
}

impl Default for KeyEventHandler {
    fn default() -> Self {
        Self::vim_mode()
    }
}

impl KeyEventHandler {
    /// Creates a new `KeyEventHandler`.
    #[must_use]
    pub fn new(register: HashMap<KeyEventRegister, Action>, capture_on_insert: bool) -> Self {
        Self {
            lookup: Vec::new(),
            register,
            capture_on_insert,
            pending_char: None,
            count: Count::default(),
        }
    }

    /// Creates a new `KeyEventHandler` with vim keybindings.
    #[must_use]
    pub fn vim_mode() -> Self {
        let register: HashMap<KeyEventRegister, Action> = vim_keybindings();
        Self {
            lookup: Vec::new(),
            register,
            capture_on_insert: false,
            pending_char: None,
            count: Count::default(),
        }
    }

    // Creates a new `KeyEventHandler` with emacs keybindings.
    #[must_use]
    pub fn emacs_mode() -> Self {
        let register: HashMap<KeyEventRegister, Action> = emacs_keybindings();
        Self {
            lookup: Vec::new(),
            register,
            capture_on_insert: true,
            pending_char: None,
            count: Count::default(),
        }
    }

    /// Insert a new callback to the registry
    pub fn insert<T>(&mut self, key: KeyEventRegister, action: T)
    where
        T: Into<Action>,
    {
        self.register.insert(key, action.into());
    }

    /// Extents the register with the contents of an iterator
    pub fn extend<T, U>(&mut self, iter: T)
    where
        U: Into<Action>,
        T: IntoIterator<Item = (KeyEventRegister, U)>,
    {
        self.register
            .extend(iter.into_iter().map(|(k, v)| (k, v.into())));
    }

    /// Remove a callback from the registry
    pub fn remove(&mut self, key: &KeyEventRegister) {
        self.register.remove(key);
    }

    /// Returns an action for a specific register key, if present.
    /// Returns an action only if there is an exact match. If there
    /// are multiple matches or an inexact match, the specified key
    /// is appended to the lookup vector.
    /// If there is an exact match or if none of the keys in the registry
    /// starts with the current sequence, the lookup sequence is reset.
    #[must_use]
    fn get(&mut self, c: KeyInput, mode: EditorMode) -> Option<Action> {
        self.lookup.push(c);
        let key = KeyEventRegister::new(self.lookup.clone(), mode);

        match self
            .register
            .keys()
            .filter(|k| k.mode == key.mode && k.keys.starts_with(&key.keys))
            .count()
        {
            0 => {
                self.lookup.clear();
                None
            }
            1 => self.register.get(&key).map(|action| {
                self.lookup.clear();
                action.clone()
            }),
            _ => None,
        }
    }
}

#[allow(clippy::too_many_lines)]
fn vim_keybindings() -> HashMap<KeyEventRegister, Action> {
    #[allow(unused_mut)]
    let mut map = HashMap::from([
        // Go into normal mode
        (
            KeyEventRegister::i(vec![KeyInput::new(KeyCode::Esc)]),
            SwitchMode(EditorMode::Normal).into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::new(KeyCode::Esc)]),
            SwitchMode(EditorMode::Normal).into(),
        ),
        // Go into insert mode
        (
            KeyEventRegister::n(vec![KeyInput::new('i')]),
            SwitchMode(EditorMode::Insert).into(),
        ),
        // Go into visual mode
        (
            KeyEventRegister::n(vec![KeyInput::new('v')]),
            SwitchMode(EditorMode::Visual).into(),
        ),
        // Goes into search mode and starts of a new search.
        (
            KeyEventRegister::n(vec![KeyInput::new('/')]),
            StartSearch.chain(SwitchMode(EditorMode::Search)).into(),
        ),
        // Trigger initial search
        (
            KeyEventRegister::s(vec![KeyInput::new(KeyCode::Enter)]),
            FindFirst.chain(SwitchMode(EditorMode::Normal)).into(),
        ),
        // Find next
        (
            KeyEventRegister::n(vec![KeyInput::new('n')]),
            FindNext.into(),
        ),
        // Find previous
        (
            KeyEventRegister::n(vec![KeyInput::shift('N')]),
            FindPrevious.into(),
        ),
        // Clear search
        (
            KeyEventRegister::s(vec![KeyInput::new(KeyCode::Esc)]),
            StopSearch.chain(SwitchMode(EditorMode::Normal)).into(),
        ),
        // Delete last character from search
        (
            KeyEventRegister::s(vec![KeyInput::new(KeyCode::Backspace)]),
            RemoveCharFromSearch.into(),
        ),
        // Go into insert mode and move one char forward
        (
            KeyEventRegister::n(vec![KeyInput::new('a')]),
            SwitchMode(EditorMode::Insert).chain(MoveForward(1)).into(),
        ),
        // Move cursor forward
        (
            KeyEventRegister::n(vec![KeyInput::new('l')]),
            MoveForward(1).into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::new('l')]),
            MoveForward(1).into(),
        ),
        (
            KeyEventRegister::n(vec![KeyInput::new(KeyCode::Right)]),
            MoveForward(1).into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::new(KeyCode::Right)]),
            MoveForward(1).into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::new(KeyCode::Right)]),
            MoveForward(1).into(),
        ),
        // Move cursor backward
        (
            KeyEventRegister::n(vec![KeyInput::new('h')]),
            MoveBackward(1).into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::new('h')]),
            MoveBackward(1).into(),
        ),
        (
            KeyEventRegister::n(vec![KeyInput::new(KeyCode::Left)]),
            MoveBackward(1).into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::new(KeyCode::Left)]),
            MoveBackward(1).into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::new(KeyCode::Left)]),
            MoveBackward(1).into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::ctrl(KeyCode::Right)]),
            MoveWordForward(1).into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::ctrl(KeyCode::Left)]),
            MoveWordBackward(1).into(),
        ),
        // Readline-style movement in insert mode
        (
            KeyEventRegister::i(vec![KeyInput::ctrl('f')]),
            MoveForward(1).into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::ctrl('b')]),
            MoveBackward(1).into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::alt('f')]),
            MoveWordForward(1).into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::alt('b')]),
            MoveWordBackward(1).into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::ctrl('a')]),
            MoveToStartOfLine().into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::ctrl('e')]),
            MoveToEndOfLine().into(),
        ),
        // Move cursor up
        (
            KeyEventRegister::n(vec![KeyInput::new('k')]),
            MoveUp(1).into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::new('k')]),
            MoveUp(1).into(),
        ),
        (
            KeyEventRegister::n(vec![KeyInput::new(KeyCode::Up)]),
            MoveUp(1).into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::new(KeyCode::Up)]),
            MoveUp(1).into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::new(KeyCode::Up)]),
            MoveUp(1).into(),
        ),
        // Move cursor down
        (
            KeyEventRegister::n(vec![KeyInput::new('j')]),
            MoveDown(1).into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::new('j')]),
            MoveDown(1).into(),
        ),
        (
            KeyEventRegister::n(vec![KeyInput::new(KeyCode::Down)]),
            MoveDown(1).into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::new(KeyCode::Down)]),
            MoveDown(1).into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::new(KeyCode::Down)]),
            MoveDown(1).into(),
        ),
        // Move one word forward/backward
        (
            KeyEventRegister::n(vec![KeyInput::new('w')]),
            MoveWordForward(1).into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::new('w')]),
            MoveWordForward(1).into(),
        ),
        // Find/till the next character on the line (target read from next key)
        (
            KeyEventRegister::n(vec![KeyInput::new('f')]),
            FindForward(None).into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::new('f')]),
            FindForward(None).into(),
        ),
        (
            KeyEventRegister::n(vec![KeyInput::new('t')]),
            TillForward(None).into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::new('t')]),
            TillForward(None).into(),
        ),
        (
            KeyEventRegister::n(vec![KeyInput::new('e')]),
            MoveWordForwardToEndOfWord(1).into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::new('e')]),
            MoveWordForwardToEndOfWord(1).into(),
        ),
        (
            KeyEventRegister::n(vec![KeyInput::new('b')]),
            MoveWordBackward(1).into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::new('b')]),
            MoveWordBackward(1).into(),
        ),
        // Move one WORD forward/backward
        (
            KeyEventRegister::n(vec![KeyInput::shift('W')]),
            MoveBigWordForward(1).into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::shift('W')]),
            MoveBigWordForward(1).into(),
        ),
        (
            KeyEventRegister::n(vec![KeyInput::shift('E')]),
            MoveBigWordForwardToEndOfWord(1).into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::shift('E')]),
            MoveBigWordForwardToEndOfWord(1).into(),
        ),
        (
            KeyEventRegister::n(vec![KeyInput::shift('B')]),
            MoveBigWordBackward(1).into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::shift('B')]),
            MoveBigWordBackward(1).into(),
        ),
        // Move cursor to start/first/last position
        (
            KeyEventRegister::n(vec![KeyInput::new('0')]),
            MoveToStartOfLine().into(),
        ),
        (
            KeyEventRegister::n(vec![KeyInput::new('_')]),
            MoveToFirst().into(),
        ),
        (
            KeyEventRegister::n(vec![KeyInput::new('$')]),
            MoveToEndOfLine().into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::new('0')]),
            MoveToStartOfLine().into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::new('_')]),
            MoveToFirst().into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::new('$')]),
            MoveToEndOfLine().into(),
        ),
        (
            KeyEventRegister::n(vec![KeyInput::ctrl('d')]),
            MoveHalfPageDown().into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::ctrl('d')]),
            MoveHalfPageDown().into(),
        ),
        (
            KeyEventRegister::n(vec![KeyInput::ctrl('u')]),
            MoveHalfPageUp().into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::ctrl('u')]),
            MoveHalfPageUp().into(),
        ),
        // Page up/down for full page navigation
        (
            KeyEventRegister::n(vec![KeyInput::new(KeyCode::PageDown)]),
            MovePageDown().into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::new(KeyCode::PageDown)]),
            MovePageDown().into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::new(KeyCode::PageDown)]),
            MovePageDown().into(),
        ),
        (
            KeyEventRegister::n(vec![KeyInput::new(KeyCode::PageUp)]),
            MovePageUp().into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::new(KeyCode::PageUp)]),
            MovePageUp().into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::new(KeyCode::PageUp)]),
            MovePageUp().into(),
        ),
        // `Home` and `End` go to first/last position in a line
        (
            KeyEventRegister::i(vec![KeyInput::new(KeyCode::Home)]),
            MoveToStartOfLine().into(),
        ),
        (
            KeyEventRegister::n(vec![KeyInput::new(KeyCode::Home)]),
            MoveToStartOfLine().into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::new(KeyCode::Home)]),
            MoveToStartOfLine().into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::new(KeyCode::End)]),
            MoveToEndOfLine().into(),
        ),
        (
            KeyEventRegister::n(vec![KeyInput::new(KeyCode::End)]),
            MoveToEndOfLine().into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::new(KeyCode::End)]),
            MoveToEndOfLine().into(),
        ),
        // `Ctrl+u` deltes from cursor to first non-whitespace character in insert mode
        (
            KeyEventRegister::i(vec![KeyInput::ctrl('u')]),
            DeleteToFirstCharOfLine.into(),
        ),
        // Move cursor to start/first/last position and enter insert mode
        (
            KeyEventRegister::n(vec![KeyInput::shift('I')]),
            SwitchMode(EditorMode::Insert).chain(MoveToFirst()).into(),
        ),
        (
            KeyEventRegister::n(vec![KeyInput::shift('A')]),
            SwitchMode(EditorMode::Insert)
                .chain(MoveToEndOfLine())
                .chain(MoveForward(1))
                .into(),
        ),
        // Move cursor to start/last row in the buffer
        (
            KeyEventRegister::n(vec![KeyInput::new('g'), KeyInput::new('g')]),
            MoveToFirstRow().into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::new('g'), KeyInput::new('g')]),
            MoveToFirstRow().into(),
        ),
        (
            KeyEventRegister::n(vec![KeyInput::shift('G')]),
            MoveToLine(None).into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::shift('G')]),
            MoveToLine(None).into(),
        ),
        // Move cursor to the next opening/closing bracket.
        (
            KeyEventRegister::n(vec![KeyInput::new('%')]),
            MoveToMatchinBracket().into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::new('%')]),
            MoveToMatchinBracket().into(),
        ),
        // Move to next/previous paragraph boundary
        (
            KeyEventRegister::n(vec![KeyInput::new('}')]),
            MoveParagraphForward().into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::new('}')]),
            MoveParagraphForward().into(),
        ),
        (
            KeyEventRegister::n(vec![KeyInput::new('{')]),
            MoveParagraphBackward().into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::new('{')]),
            MoveParagraphBackward().into(),
        ),
        // Append/insert new line and switch into insert mode
        (
            KeyEventRegister::n(vec![KeyInput::new('o')]),
            SwitchMode(EditorMode::Insert)
                .chain(AppendNewline(1))
                .into(),
        ),
        (
            KeyEventRegister::n(vec![KeyInput::shift('O')]),
            SwitchMode(EditorMode::Insert)
                .chain(InsertNewline(1))
                .into(),
        ),
        // Insert a line break
        (
            KeyEventRegister::i(vec![KeyInput::new(KeyCode::Enter)]),
            LineBreak(1).into(),
        ),
        // Remove the current character
        (
            KeyEventRegister::n(vec![KeyInput::new('x')]),
            RemoveChar(1).into(),
        ),
        (
            KeyEventRegister::n(vec![KeyInput::new(KeyCode::Delete)]),
            RemoveChar(1).into(),
        ),
        // Delete the previous character
        (
            KeyEventRegister::i(vec![KeyInput::new(KeyCode::Backspace)]),
            DeleteChar(1).into(),
        ),
        // Delete the previous character
        (
            KeyEventRegister::i(vec![KeyInput::ctrl('h')]),
            DeleteChar(1).into(),
        ),
        // Delete the next character
        (
            KeyEventRegister::i(vec![KeyInput::new(KeyCode::Delete)]),
            DeleteCharForward(1).into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::ctrl('d')]),
            DeleteCharForward(1).into(),
        ),
        // Delete the previous word
        (
            KeyEventRegister::i(vec![KeyInput::ctrl('w')]),
            DeleteWordBackward(1).into(),
        ),
        // Delete from the cursor to the end of the line
        (
            KeyEventRegister::i(vec![KeyInput::ctrl('k')]),
            DeleteToEndOfLine.into(),
        ),
        // Delete from the cursor to the end of the line
        (
            KeyEventRegister::n(vec![KeyInput::shift('D')]),
            DeleteToEndOfLine.into(),
        ),
        // Delete the current selection
        (
            KeyEventRegister::v(vec![KeyInput::new('d')]),
            DeleteSelection.chain(SwitchMode(EditorMode::Normal)).into(),
        ),
        // Join the current line with the line below
        (
            KeyEventRegister::n(vec![KeyInput::shift('J')]),
            JoinLineWithLineBelow.into(),
        ),
        // Select inner word between delimiters
        (
            KeyEventRegister::v(vec![KeyInput::new('i'), KeyInput::new('w')]),
            SelectInnerWord.into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::new('i'), KeyInput::new('"')]),
            SelectInnerBetween::new('"', '"').into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::new('i'), KeyInput::new('\'')]),
            SelectInnerBetween::new('\'', '\'').into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::new('i'), KeyInput::new('(')]),
            SelectInnerBetween::new('(', ')').into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::new('i'), KeyInput::new(')')]),
            SelectInnerBetween::new('(', ')').into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::new('i'), KeyInput::new('{')]),
            SelectInnerBetween::new('{', '}').into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::new('i'), KeyInput::new('}')]),
            SelectInnerBetween::new('{', '}').into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::new('i'), KeyInput::new('[')]),
            SelectInnerBetween::new('[', ']').into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::new('i'), KeyInput::new(']')]),
            SelectInnerBetween::new('[', ']').into(),
        ),
        // Change selection
        (
            KeyEventRegister::v(vec![KeyInput::new('c')]),
            SwitchMode(EditorMode::Insert).chain(ChangeSelection).into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::new('x')]),
            DeleteSelection.chain(SwitchMode(EditorMode::Normal)).into(),
        ),
        // Select  the line
        (
            KeyEventRegister::n(vec![KeyInput::shift('V')]),
            SelectLine.into(),
        ),
        // Undo
        (KeyEventRegister::n(vec![KeyInput::new('u')]), Undo.into()),
        // Redo
        (KeyEventRegister::n(vec![KeyInput::ctrl('r')]), Redo.into()),
        // Repeat the last change
        (
            KeyEventRegister::n(vec![KeyInput::new('.')]),
            RepeatLastChange.into(),
        ),
        // Copy
        (
            KeyEventRegister::v(vec![KeyInput::new('y')]),
            CopySelection.chain(SwitchMode(EditorMode::Normal)).into(),
        ),
        // Paste
        (KeyEventRegister::n(vec![KeyInput::new('p')]), Paste.into()),
        (
            KeyEventRegister::n(vec![KeyInput::shift('P')]),
            PasteBefore.into(),
        ),
        (
            KeyEventRegister::v(vec![KeyInput::new('p')]),
            PasteOverSelection
                .chain(SwitchMode(EditorMode::Normal))
                .into(),
        ),
    ]);

    map.extend(operator_keybindings());

    // Open system editor (Ctrl+e in normal mode)
    #[cfg(feature = "system-editor")]
    map.insert(
        KeyEventRegister::n(vec![KeyInput::ctrl('e')]),
        OpenSystemEditor.into(),
    );

    map
}

/// Combines each operator (`d`, `c`, `y`) with each motion and text object,
/// e.g. `dw`, `c$`, `yiw`. Doubling an operator (`dd`, `cc`, `yy`) acts on
/// whole lines.
fn operator_keybindings() -> Vec<(KeyEventRegister, Action)> {
    let operators = [
        ('d', Operator::Delete),
        ('c', Operator::Change),
        ('y', Operator::Yank),
    ];

    let mut targets: Vec<(Vec<KeyInput>, Action)> = vec![
        (vec![KeyInput::new('h')], MoveBackward(1).into()),
        (vec![KeyInput::new('j')], MoveDown(1).into()),
        (vec![KeyInput::new('k')], MoveUp(1).into()),
        (vec![KeyInput::new('l')], MoveForward(1).into()),
        (vec![KeyInput::new('w')], MoveWordForward(1).into()),
        (vec![KeyInput::shift('W')], MoveBigWordForward(1).into()),
        (
            vec![KeyInput::new('e')],
            MoveWordForwardToEndOfWord(1).into(),
        ),
        (
            vec![KeyInput::shift('E')],
            MoveBigWordForwardToEndOfWord(1).into(),
        ),
        (vec![KeyInput::new('b')], MoveWordBackward(1).into()),
        (vec![KeyInput::shift('B')], MoveBigWordBackward(1).into()),
        (vec![KeyInput::new('0')], MoveToStartOfLine().into()),
        (vec![KeyInput::new('_')], MoveToFirst().into()),
        (vec![KeyInput::new('$')], MoveToEndOfLine().into()),
        (
            vec![KeyInput::new('g'), KeyInput::new('g')],
            MoveToFirstRow().into(),
        ),
        (vec![KeyInput::shift('G')], MoveToLine(None).into()),
        (vec![KeyInput::new('%')], MoveToMatchinBracket().into()),
        (vec![KeyInput::new('{')], MoveParagraphBackward().into()),
        (vec![KeyInput::new('}')], MoveParagraphForward().into()),
        (vec![KeyInput::new('f')], FindForward(None).into()),
        (vec![KeyInput::new('t')], TillForward(None).into()),
        (
            vec![KeyInput::new('i'), KeyInput::new('w')],
            SelectInnerWord.into(),
        ),
        (
            vec![KeyInput::new('i'), KeyInput::shift('W')],
            SelectInnerBigWord.into(),
        ),
    ];
    let delimiters = [
        ('"', '"', '"'),
        ('\'', '\'', '\''),
        ('(', '(', ')'),
        (')', '(', ')'),
        ('{', '{', '}'),
        ('}', '{', '}'),
        ('[', '[', ']'),
        (']', '[', ']'),
    ];
    for (key, opening, closing) in delimiters {
        targets.push((
            vec![KeyInput::new('i'), KeyInput::new(key)],
            SelectInnerBetween::new(opening, closing).into(),
        ));
    }

    let mut bindings = Vec::new();
    for (operator_key, operator) in operators {
        bindings.push((
            KeyEventRegister::n(vec![KeyInput::new(operator_key); 2]),
            OperatorMotion::new(operator, WholeLines(1)).into(),
        ));
        for (target_keys, target) in &targets {
            let mut keys = vec![KeyInput::new(operator_key)];
            keys.extend(target_keys);
            bindings.push((
                KeyEventRegister::n(keys),
                OperatorMotion::new(operator, target.clone()).into(),
            ));
        }
    }
    bindings
}

#[allow(clippy::too_many_lines)]
fn emacs_keybindings() -> HashMap<KeyEventRegister, Action> {
    HashMap::from([
        (
            KeyEventRegister::i(vec![KeyInput::ctrl('s')]),
            StartSearch.chain(SwitchMode(EditorMode::Search)).into(),
        ),
        (
            KeyEventRegister::s(vec![KeyInput::ctrl('s')]),
            FindNext.into(),
        ),
        (
            KeyEventRegister::s(vec![KeyInput::ctrl('r')]),
            FindPrevious.into(),
        ),
        (
            KeyEventRegister::s(vec![KeyInput::new(KeyCode::Enter)]),
            SelectCurrentSearch
                .chain(SwitchMode(EditorMode::Insert))
                .into(),
        ),
        (
            KeyEventRegister::s(vec![KeyInput::ctrl('g')]),
            StopSearch.chain(SwitchMode(EditorMode::Insert)).into(),
        ),
        (
            KeyEventRegister::s(vec![KeyInput::new(KeyCode::Backspace)]),
            RemoveCharFromSearch.into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::ctrl('f')]),
            MoveForward(1).into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::new(KeyCode::Right)]),
            MoveForward(1).into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::ctrl('b')]),
            MoveBackward(1).into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::new(KeyCode::Left)]),
            MoveBackward(1).into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::ctrl('p')]),
            MoveUp(1).into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::new(KeyCode::Up)]),
            MoveUp(1).into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::ctrl('n')]),
            MoveDown(1).into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::new(KeyCode::Down)]),
            MoveDown(1).into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::alt('f')]),
            MoveWordForward(1).into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::alt('b')]),
            MoveWordBackward(1).into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::ctrl(KeyCode::Right)]),
            MoveWordForward(1).into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::ctrl(KeyCode::Left)]),
            MoveWordBackward(1).into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::ctrl('v')]),
            MoveHalfPageDown().into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::alt('v')]),
            MoveHalfPageUp().into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::new(KeyCode::PageDown)]),
            MovePageDown().into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::new(KeyCode::PageUp)]),
            MovePageUp().into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::alt('<')]),
            MoveToFirstRow().into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::alt('>')]),
            MoveToLastRow().into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::ctrl('a')]),
            MoveToStartOfLine().into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::new(KeyCode::Home)]),
            MoveToStartOfLine().into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::new(KeyCode::End)]),
            MoveToEndOfLine().into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::ctrl('e')]),
            MoveToEndOfLine().into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::alt('u')]),
            DeleteToFirstCharOfLine.into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::ctrl('k')]),
            DeleteToEndOfLine.into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::ctrl('o')]),
            LineBreak(1)
                .chain(MoveUp(1))
                .chain(MoveToEndOfLine())
                .into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::new(KeyCode::Enter)]),
            LineBreak(1).into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::ctrl('j')]),
            LineBreak(1).into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::new(KeyCode::Backspace)]),
            DeleteChar(1).into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::ctrl('h')]),
            DeleteChar(1).into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::new(KeyCode::Delete)]),
            DeleteCharForward(1).into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::ctrl('d')]),
            DeleteCharForward(1).into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::alt('d')]),
            DeleteWordForward(1).into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::alt(KeyCode::Backspace)]),
            DeleteWordBackward(1).into(),
        ),
        (
            KeyEventRegister::i(vec![KeyInput::ctrl('w')]),
            DeleteWordBackward(1).into(),
        ),
        (KeyEventRegister::i(vec![KeyInput::ctrl('u')]), Undo.into()),
        (KeyEventRegister::i(vec![KeyInput::ctrl('r')]), Redo.into()),
        (KeyEventRegister::i(vec![KeyInput::ctrl('y')]), Paste.into()),
        #[cfg(feature = "system-editor")]
        (
            KeyEventRegister::i(vec![KeyInput::alt('e')]),
            OpenSystemEditor.into(),
        ),
    ])
}

#[derive(Clone, Eq, PartialEq, Hash, Debug)]
pub struct KeyInputSequence(Vec<KeyInput>);

impl KeyInputSequence {
    #[must_use]
    pub fn new(keys: Vec<KeyInput>) -> Self {
        KeyInputSequence(keys)
    }
}

impl From<Vec<KeyInput>> for KeyInputSequence {
    fn from(keys: Vec<KeyInput>) -> Self {
        KeyInputSequence(keys)
    }
}

#[allow(deprecated)]
impl From<Vec<deprecated::KeyEvent>> for KeyInputSequence {
    fn from(events: Vec<deprecated::KeyEvent>) -> Self {
        KeyInputSequence(events.into_iter().map(Into::into).collect())
    }
}

impl From<KeyInputSequence> for Vec<KeyInput> {
    fn from(seq: KeyInputSequence) -> Self {
        seq.0
    }
}

#[derive(Clone, Eq, PartialEq, Hash, Debug)]
pub struct KeyEventRegister {
    keys: Vec<KeyInput>,
    mode: EditorMode,
}

type RegisterCB = fn(&mut EditorState);

#[derive(Clone, Debug)]
struct RegisterVal(pub fn(&mut EditorState));

impl KeyEventRegister {
    pub fn new<T>(key: T, mode: EditorMode) -> Self
    where
        T: Into<KeyInputSequence>,
    {
        Self {
            keys: key.into().into(),
            mode,
        }
    }

    pub fn n<T>(key: T) -> Self
    where
        T: Into<KeyInputSequence>,
    {
        Self::new(key, EditorMode::Normal)
    }

    pub fn v<T>(key: T) -> Self
    where
        T: Into<KeyInputSequence>,
    {
        Self::new(key, EditorMode::Visual)
    }

    pub fn i<T>(key: T) -> Self
    where
        T: Into<KeyInputSequence>,
    {
        Self::new(key, EditorMode::Insert)
    }

    pub fn s<T>(key: T) -> Self
    where
        T: Into<KeyInputSequence>,
    {
        Self::new(key, EditorMode::Search)
    }
}

impl KeyEventHandler {
    pub(crate) fn on_event<T>(&mut self, key: T, state: &mut EditorState)
    where
        T: Into<KeyInput> + Copy + std::fmt::Debug,
    {
        let mode = state.mode;
        let key_input = key.into().normalize_altgr();

        // Always insert characters in insert mode
        if mode == EditorMode::Insert {
            if let input::KeyCode::Char(c) = key_input.key {
                if key_input.modifiers == input::Modifiers::NONE
                    || key_input.modifiers == input::Modifiers::SHIFT
                {
                    if self.capture_on_insert {
                        state.capture();
                    }
                    InsertChar(c).execute(state);
                    return;
                }
            }

            if matches!(key_input.key, input::KeyCode::Tab)
                && key_input.modifiers == input::Modifiers::NONE
            {
                if self.capture_on_insert {
                    state.capture();
                }
                InsertChar('\t').execute(state);
                return;
            }
        }

        // Always add characters to search in search mode
        if mode == EditorMode::Search {
            if let input::KeyCode::Char(c) = key_input.key {
                if key_input.modifiers == input::Modifiers::NONE {
                    AppendCharToSearch(c).execute(state);
                    return;
                }
            }
        }

        // An action from a previous key is waiting for input.
        if let Some(mut action) = self.pending_char.take() {
            if let input::KeyCode::Char(c) = key_input.key {
                if let Some(slot) = action.char_arg() {
                    *slot = Some(c);
                }
                state.execute_recorded(action);
            }
            return;
        }

        // Digits form a count in normal and visual mode. A leading `0` is
        // still the motion to the start of the line.
        if matches!(mode, EditorMode::Normal | EditorMode::Visual)
            && key_input.modifiers == input::Modifiers::NONE
        {
            if let input::KeyCode::Char(c) = key_input.key {
                if let Some(digit) = c.to_digit(10) {
                    if digit != 0 || self.count.is_typing() {
                        self.count.push_digit(digit as usize);
                        return;
                    }
                }
            }
        }
        self.count.finish();

        // Else lookup an action from the register. Actions that still need a
        // character argument are held back until the next keystroke.
        if let Some(mut action) = self.get(key_input, mode) {
            if let Some(count) = self.count.take() {
                action.set_count(count);
            }
            if action.char_arg().is_some_and(|slot| slot.is_none()) {
                self.pending_char = Some(action);
            } else {
                state.execute_recorded(action);
            }
        } else if self.lookup.is_empty() {
            // The keys match no binding, so the count is dropped as well.
            self.count = Count::default();
        }
    }
}

/// A count typed before a command or before its motion. The counts in `2d3w`
/// multiply, so it deletes six words.
#[derive(Clone, Debug, Default)]
struct Count {
    /// The product of the counts typed before, like the `2` in `2d3w`.
    finished: Option<usize>,
    /// The count currently being typed.
    typing: Option<usize>,
}

impl Count {
    /// Keeps a mistyped count from running a command almost forever.
    const MAX: usize = 999_999;

    fn is_typing(&self) -> bool {
        self.typing.is_some()
    }

    fn push_digit(&mut self, digit: usize) {
        let typed = self.typing.unwrap_or(0) * 10 + digit;
        self.typing = Some(typed.min(Self::MAX));
    }

    /// Ends the count being typed, e.g. when `d` follows the `2` in `2d3w`.
    fn finish(&mut self) {
        if let Some(typed) = self.typing.take() {
            let total = self.finished.unwrap_or(1).saturating_mul(typed);
            self.finished = Some(total.min(Self::MAX));
        }
    }

    fn take(&mut self) -> Option<usize> {
        self.finish();
        self.finished.take()
    }
}

#[cfg(test)]
mod tests {
    #[allow(deprecated)]
    use super::deprecated::KeyEvent;
    use super::*;
    use crate::clipboard::ClipboardTrait;

    #[test]
    #[allow(deprecated)]
    fn test_key_event_register_with_key_event() {
        let register = KeyEventRegister::n(vec![KeyEvent::Ctrl('a'), KeyEvent::Char('b')]);
        assert_eq!(register.mode, EditorMode::Normal);
        assert_eq!(register.keys.len(), 2);

        assert_eq!(register.keys[0], KeyInput::ctrl('a'));
        assert_eq!(register.keys[1], KeyInput::new('b'));
    }

    #[test]
    fn test_key_event_register_with_key_input() {
        let register = KeyEventRegister::i(vec![KeyInput::ctrl('a'), KeyInput::new('b')]);
        assert_eq!(register.mode, EditorMode::Insert);
        assert_eq!(register.keys.len(), 2);

        assert_eq!(register.keys[0], KeyInput::ctrl('a'));
        assert_eq!(register.keys[1], KeyInput::new('b'));
    }

    #[test]
    fn test_key_event_register_with_crossterm() {
        use crossterm::event::{KeyCode as CTKeyCode, KeyEvent as CTKeyEvent, KeyModifiers};

        let ct_key_event = CTKeyEvent::new(CTKeyCode::Char('a'), KeyModifiers::CONTROL);
        let key_input: KeyInput = ct_key_event.into();

        let register = KeyEventRegister::v(vec![key_input, KeyInput::new(CTKeyCode::Enter)]);
        assert_eq!(register.mode, EditorMode::Visual);
        assert_eq!(register.keys.len(), 2);

        assert_eq!(register.keys[0], KeyInput::ctrl('a'));
        assert_eq!(register.keys[1], KeyInput::new(CTKeyCode::Enter));
    }

    #[test]
    fn test_insert_hello_world() {
        use crate::EditorState;

        let mut state = EditorState::default();
        state.mode = EditorMode::Insert;

        let mut handler = KeyEventHandler::default();

        let inputs = vec![
            KeyInput::shift('H'),
            KeyInput::new('e'),
            KeyInput::new('l'),
            KeyInput::new('l'),
            KeyInput::new('o'),
            KeyInput::new(' '),
            KeyInput::shift('W'),
            KeyInput::new('o'),
            KeyInput::new('r'),
            KeyInput::new('l'),
            KeyInput::new('d'),
            KeyInput::shift('!'),
            KeyInput::new(KeyCode::Enter),
            KeyInput::shift('H'),
            KeyInput::new('i'),
            KeyInput::shift('!'),
        ];

        for input in inputs {
            handler.on_event(input, &mut state);
        }

        assert_eq!(state.lines.to_string(), String::from("Hello World!\nHi!"));
    }

    #[test]
    fn test_dot_repeats_last_change() {
        use crate::{EditorState, Index2, Lines};

        let mut state = EditorState::new(Lines::from("aaaa"));
        let mut handler = KeyEventHandler::default();
        state.cursor = Index2::new(0, 0);

        // `x` deletes one character, `.` repeats it twice more.
        handler.on_event(KeyInput::new('x'), &mut state);
        handler.on_event(KeyInput::new('.'), &mut state);
        handler.on_event(KeyInput::new('.'), &mut state);
        assert_eq!(state.lines.to_string(), "a");
    }

    #[test]
    fn test_dot_repeats_multikey_change() {
        use crate::{EditorState, Index2, Lines};

        let mut state = EditorState::new(Lines::from("one two three"));
        let mut handler = KeyEventHandler::default();
        state.cursor = Index2::new(0, 0);

        // `dw` deletes a word forward; `.` repeats the whole multi-key command.
        handler.on_event(KeyInput::new('d'), &mut state);
        handler.on_event(KeyInput::new('w'), &mut state);
        assert_eq!(state.lines.to_string(), "two three");

        handler.on_event(KeyInput::new('.'), &mut state);
        assert_eq!(state.lines.to_string(), "three");
    }

    #[test]
    fn test_dot_is_noop_without_prior_change() {
        use crate::{EditorState, Lines};

        let mut state = EditorState::new(Lines::from("hello"));
        let mut handler = KeyEventHandler::default();

        // Motions are not changes, so `.` has nothing to repeat.
        handler.on_event(KeyInput::new('l'), &mut state);
        handler.on_event(KeyInput::new('.'), &mut state);
        assert_eq!(state.lines.to_string(), "hello");
    }

    #[test]
    fn test_dot_repeats_change_inner_word() {
        use crate::{EditorState, Index2, Lines};

        let mut state = EditorState::new(Lines::from("foo bar baz"));
        let mut handler = KeyEventHandler::default();
        state.cursor = Index2::new(0, 0);

        // `ciw` changes the inner word, then we type replacement text and Esc.
        handler.on_event(KeyInput::new('c'), &mut state);
        handler.on_event(KeyInput::new('i'), &mut state);
        handler.on_event(KeyInput::new('w'), &mut state);
        handler.on_event(KeyInput::new('x'), &mut state);
        handler.on_event(KeyInput::new('y'), &mut state);
        handler.on_event(KeyInput::new(KeyCode::Esc), &mut state);
        assert_eq!(state.lines.to_string(), "xy bar baz");
        assert_eq!(state.mode, EditorMode::Normal);
        // Cursor rests on the last inserted character (Vim-style), not after it.
        assert_eq!(state.cursor, Index2::new(0, 1));

        // Move onto the next word and repeat the whole change with `.`.
        handler.on_event(KeyInput::new('w'), &mut state);
        handler.on_event(KeyInput::new('.'), &mut state);
        assert_eq!(state.lines.to_string(), "xy xy baz");
        assert_eq!(state.mode, EditorMode::Normal);
        // Mid-line too, the cursor lands on the last inserted character (the
        // second `y`), not on the trailing space after the word.
        assert_eq!(state.cursor, Index2::new(0, 4));
    }

    #[test]
    fn test_dot_repeats_insert_session() {
        use crate::{EditorState, Index2, Lines};

        let mut state = EditorState::new(Lines::from("ab"));
        let mut handler = KeyEventHandler::default();
        state.cursor = Index2::new(0, 0);

        // `i` opens an insert session; type `X` and leave with Esc.
        handler.on_event(KeyInput::new('i'), &mut state);
        handler.on_event(KeyInput::new('X'), &mut state);
        handler.on_event(KeyInput::new(KeyCode::Esc), &mut state);
        assert_eq!(state.lines.to_string(), "Xab");
        assert_eq!(state.mode, EditorMode::Normal);

        // `.` replays the whole insert session at the cursor.
        handler.on_event(KeyInput::new('.'), &mut state);
        assert_eq!(state.lines.to_string(), "XXab");
        assert_eq!(state.mode, EditorMode::Normal);
    }

    #[test]
    fn test_dot_repeats_change_word() {
        use crate::{EditorState, Index2, Lines};

        let mut state = EditorState::new(Lines::from("one two three"));
        let mut handler = KeyEventHandler::default();
        state.cursor = Index2::new(0, 0);

        // `cw` changes the word under the cursor; type `X` and leave insert.
        handler.on_event(KeyInput::new('c'), &mut state);
        handler.on_event(KeyInput::new('w'), &mut state);
        handler.on_event(KeyInput::new('X'), &mut state);
        handler.on_event(KeyInput::new(KeyCode::Esc), &mut state);
        assert_eq!(state.lines.to_string(), "X two three");

        // Put the cursor on the next word and repeat the change with `.`.
        state.cursor = Index2::new(0, 2);
        handler.on_event(KeyInput::new('.'), &mut state);
        assert_eq!(state.lines.to_string(), "X X three");
        assert_eq!(state.mode, EditorMode::Normal);
    }

    #[test]
    fn test_dot_repeats_open_line() {
        use crate::{EditorState, Index2, Lines};

        let mut state = EditorState::new(Lines::from("a\nb"));
        let mut handler = KeyEventHandler::default();
        state.cursor = Index2::new(0, 0);

        // `o` opens a line below and enters insert; type `X` and leave.
        handler.on_event(KeyInput::new('o'), &mut state);
        handler.on_event(KeyInput::new('X'), &mut state);
        handler.on_event(KeyInput::new(KeyCode::Esc), &mut state);
        assert_eq!(state.lines.to_string(), "a\nX\nb");

        // `.` opens another line below the current one and replays the text.
        handler.on_event(KeyInput::new('.'), &mut state);
        assert_eq!(state.lines.to_string(), "a\nX\nX\nb");
        assert_eq!(state.mode, EditorMode::Normal);
    }

    #[test]
    fn test_dot_repeats_delete_line() {
        use crate::{EditorState, Index2, Lines};

        let mut state = EditorState::new(Lines::from("a\nb\nc\nd"));
        let mut handler = KeyEventHandler::default();
        state.cursor = Index2::new(0, 0);

        // `dd` deletes the current line; `.` repeats it.
        handler.on_event(KeyInput::new('d'), &mut state);
        handler.on_event(KeyInput::new('d'), &mut state);
        assert_eq!(state.lines.to_string(), "b\nc\nd");

        handler.on_event(KeyInput::new('.'), &mut state);
        assert_eq!(state.lines.to_string(), "c\nd");
    }

    #[test]
    fn test_find_forward_moves_onto_char() {
        use crate::{EditorState, Index2, Lines};

        let mut state = EditorState::new(Lines::from("hello world"));
        let mut handler = KeyEventHandler::default();
        state.cursor = Index2::new(0, 0);

        // `fo` moves onto the next `o`.
        handler.on_event(KeyInput::new('f'), &mut state);
        handler.on_event(KeyInput::new('o'), &mut state);
        assert_eq!(state.cursor, Index2::new(0, 4));

        // Repeating `fo` finds the following `o`, not the current one.
        handler.on_event(KeyInput::new('f'), &mut state);
        handler.on_event(KeyInput::new('o'), &mut state);
        assert_eq!(state.cursor, Index2::new(0, 7));
    }

    #[test]
    fn test_till_forward_moves_before_char() {
        use crate::{EditorState, Index2, Lines};

        let mut state = EditorState::new(Lines::from("hello world"));
        let mut handler = KeyEventHandler::default();
        state.cursor = Index2::new(0, 0);

        // `to` moves just before the next `o`.
        handler.on_event(KeyInput::new('t'), &mut state);
        handler.on_event(KeyInput::new('o'), &mut state);
        assert_eq!(state.cursor, Index2::new(0, 3));
    }

    #[test]
    fn test_find_forward_missing_char_is_noop() {
        use crate::{EditorState, Index2, Lines};

        let mut state = EditorState::new(Lines::from("hello world"));
        let mut handler = KeyEventHandler::default();
        state.cursor = Index2::new(0, 0);

        // No `z` to the right, so the cursor does not move.
        handler.on_event(KeyInput::new('f'), &mut state);
        handler.on_event(KeyInput::new('z'), &mut state);
        assert_eq!(state.cursor, Index2::new(0, 0));
    }

    #[test]
    fn test_find_forward_extends_visual_selection() {
        use crate::{EditorState, Index2, Lines};

        let mut state = EditorState::new(Lines::from("hello world"));
        let mut handler = KeyEventHandler::default();
        state.cursor = Index2::new(0, 0);

        // In visual mode, `fo` extends the selection onto the next `o`.
        handler.on_event(KeyInput::new('v'), &mut state);
        handler.on_event(KeyInput::new('f'), &mut state);
        handler.on_event(KeyInput::new('o'), &mut state);
        assert_eq!(state.cursor, Index2::new(0, 4));
        assert!(state.selection.is_some());
    }

    #[test]
    fn test_delete_find_forward() {
        use crate::{EditorState, Index2, Lines};

        let mut state = EditorState::new(Lines::from("hello world"));
        let mut handler = KeyEventHandler::default();
        state.cursor = Index2::new(0, 0);

        // `dfo` deletes up to and including the first `o`.
        handler.on_event(KeyInput::new('d'), &mut state);
        handler.on_event(KeyInput::new('f'), &mut state);
        handler.on_event(KeyInput::new('o'), &mut state);
        assert_eq!(state.lines.to_string(), " world");
        assert_eq!(state.cursor, Index2::new(0, 0));
    }

    #[test]
    fn test_delete_till_forward() {
        use crate::{EditorState, Index2, Lines};

        let mut state = EditorState::new(Lines::from("hello world"));
        let mut handler = KeyEventHandler::default();
        state.cursor = Index2::new(0, 0);

        // `dto` deletes up to (but not including) the first `o`.
        handler.on_event(KeyInput::new('d'), &mut state);
        handler.on_event(KeyInput::new('t'), &mut state);
        handler.on_event(KeyInput::new('o'), &mut state);
        assert_eq!(state.lines.to_string(), "o world");
        assert_eq!(state.cursor, Index2::new(0, 0));
    }

    #[test]
    fn test_delete_find_forward_missing_char_is_noop() {
        use crate::{EditorState, Index2, Lines};

        let mut state = EditorState::new(Lines::from("hello world"));
        let mut handler = KeyEventHandler::default();
        state.cursor = Index2::new(0, 0);

        // No `z` to the right, so nothing is deleted.
        handler.on_event(KeyInput::new('d'), &mut state);
        handler.on_event(KeyInput::new('f'), &mut state);
        handler.on_event(KeyInput::new('z'), &mut state);
        assert_eq!(state.lines.to_string(), "hello world");
        assert_eq!(state.cursor, Index2::new(0, 0));
    }

    #[test]
    fn test_dot_repeats_delete_find_forward() {
        use crate::{EditorState, Index2, Lines};

        let mut state = EditorState::new(Lines::from("a.b.c."));
        let mut handler = KeyEventHandler::default();
        state.cursor = Index2::new(0, 0);

        // `df.` deletes up to and including the first `.`; `.` repeats it.
        handler.on_event(KeyInput::new('d'), &mut state);
        handler.on_event(KeyInput::new('f'), &mut state);
        handler.on_event(KeyInput::new('.'), &mut state);
        assert_eq!(state.lines.to_string(), "b.c.");

        handler.on_event(KeyInput::new('.'), &mut state);
        assert_eq!(state.lines.to_string(), "c.");
    }

    #[test]
    fn test_change_find_forward() {
        use crate::{EditorMode, EditorState, Index2, Lines};

        let mut state = EditorState::new(Lines::from("hello world"));
        let mut handler = KeyEventHandler::default();
        state.cursor = Index2::new(0, 0);

        // `cfo` deletes up to and including the first `o` and enters insert.
        handler.on_event(KeyInput::new('c'), &mut state);
        handler.on_event(KeyInput::new('f'), &mut state);
        handler.on_event(KeyInput::new('o'), &mut state);
        assert_eq!(state.mode, EditorMode::Insert);
        handler.on_event(KeyInput::new('X'), &mut state);
        handler.on_event(KeyInput::new(KeyCode::Esc), &mut state);
        assert_eq!(state.lines.to_string(), "X world");
        assert_eq!(state.mode, EditorMode::Normal);
    }

    #[test]
    fn test_change_till_forward() {
        use crate::{EditorMode, EditorState, Index2, Lines};

        let mut state = EditorState::new(Lines::from("hello world"));
        let mut handler = KeyEventHandler::default();
        state.cursor = Index2::new(0, 0);

        // `cto` deletes up to (but not including) the first `o` and enters insert.
        handler.on_event(KeyInput::new('c'), &mut state);
        handler.on_event(KeyInput::new('t'), &mut state);
        handler.on_event(KeyInput::new('o'), &mut state);
        assert_eq!(state.mode, EditorMode::Insert);
        handler.on_event(KeyInput::new('X'), &mut state);
        handler.on_event(KeyInput::new(KeyCode::Esc), &mut state);
        assert_eq!(state.lines.to_string(), "Xo world");
        assert_eq!(state.mode, EditorMode::Normal);
    }

    #[test]
    fn test_change_find_forward_missing_char_is_noop() {
        use crate::{EditorMode, EditorState, Index2, Lines};

        let mut state = EditorState::new(Lines::from("hello world"));
        let mut handler = KeyEventHandler::default();
        state.cursor = Index2::new(0, 0);

        // No `z` to the right, so nothing changes and insert is not entered.
        handler.on_event(KeyInput::new('c'), &mut state);
        handler.on_event(KeyInput::new('f'), &mut state);
        handler.on_event(KeyInput::new('z'), &mut state);
        assert_eq!(state.lines.to_string(), "hello world");
        assert_eq!(state.mode, EditorMode::Normal);
    }

    #[test]
    fn test_visual_till_forward() {
        use crate::{EditorState, Index2, Lines};

        let mut state = EditorState::new(Lines::from("hello world"));
        let mut handler = KeyEventHandler::default();
        state.cursor = Index2::new(0, 0);

        // `vto` selects up to (but not including) the first `o`.
        handler.on_event(KeyInput::new('v'), &mut state);
        handler.on_event(KeyInput::new('t'), &mut state);
        handler.on_event(KeyInput::new('o'), &mut state);
        assert_eq!(state.cursor, Index2::new(0, 3));
        assert!(state.selection.is_some());
    }

    #[test]
    fn test_altgr_normalization_inserts_characters() {
        use crate::EditorState;
        use crossterm::event::{KeyEvent as CTKeyEvent, KeyModifiers as CTMods};

        let mut state = EditorState::default();
        state.mode = EditorMode::Insert;

        let mut handler = KeyEventHandler::emacs_mode();

        // Simulate AltGr+[ (reported as Ctrl+Alt+[ on international keyboards)
        let altgr_bracket = CTKeyEvent::new(
            crossterm::event::KeyCode::Char('['),
            CTMods::CONTROL | CTMods::ALT,
        );
        handler.on_event(altgr_bracket, &mut state);

        // Simulate AltGr+]
        let altgr_bracket_close = CTKeyEvent::new(
            crossterm::event::KeyCode::Char(']'),
            CTMods::CONTROL | CTMods::ALT,
        );
        handler.on_event(altgr_bracket_close, &mut state);

        // Simulate AltGr+{ (with shift)
        let altgr_brace = CTKeyEvent::new(
            crossterm::event::KeyCode::Char('{'),
            CTMods::CONTROL | CTMods::ALT | CTMods::SHIFT,
        );
        handler.on_event(altgr_brace, &mut state);

        // Simulate AltGr+}
        let altgr_brace_close = CTKeyEvent::new(
            crossterm::event::KeyCode::Char('}'),
            CTMods::CONTROL | CTMods::ALT | CTMods::SHIFT,
        );
        handler.on_event(altgr_brace_close, &mut state);

        assert_eq!(state.lines.to_string(), "[]{}");
    }

    #[test]
    fn test_altgr_does_not_affect_letter_keybindings() {
        use crate::EditorState;

        let mut state = EditorState::new(crate::Lines::from("Hello World"));
        state.mode = EditorMode::Insert;

        let mut handler = KeyEventHandler::emacs_mode();

        // Alt+f should move forward word, not insert 'f'
        let alt_f = KeyInput::alt('f');
        handler.on_event(alt_f, &mut state);

        // Cursor should have moved to position 6 ('W'), not inserted 'f'
        assert_eq!(state.cursor.col, 6);
        assert_eq!(state.lines.to_string(), "Hello World");
    }

    #[test]
    fn test_vim_insert_readline_keybindings() {
        use crate::EditorState;
        use crate::Index2;

        let test_cases = [
            ("ctrl+a", KeyInput::ctrl('a'), 0, "Hello World"),
            ("ctrl+e", KeyInput::ctrl('e'), 11, "Hello World"),
            ("ctrl+f", KeyInput::ctrl('f'), 7, "Hello World"),
            ("ctrl+b", KeyInput::ctrl('b'), 5, "Hello World"),
            ("alt+f", KeyInput::alt('f'), 11, "Hello World"),
            ("alt+b", KeyInput::alt('b'), 0, "Hello World"),
            ("ctrl+d", KeyInput::ctrl('d'), 6, "Hello orld"),
            ("ctrl+w", KeyInput::ctrl('w'), 0, "World"),
            ("ctrl+k", KeyInput::ctrl('k'), 6, "Hello "),
        ];

        for (name, key, expected_col, expected_text) in test_cases {
            let mut state = EditorState::new(crate::Lines::from("Hello World"));
            state.mode = EditorMode::Insert;
            state.cursor = Index2::new(0, 6);

            KeyEventHandler::vim_mode().on_event(key, &mut state);

            assert_eq!(state.cursor.col, expected_col, "{name}");
            assert_eq!(state.lines.to_string(), expected_text, "{name}");
        }
    }

    /// Types `keys` into the handler: uppercase letters are sent with shift
    /// and `\x1b` is the escape key.
    fn type_keys(handler: &mut KeyEventHandler, state: &mut EditorState, keys: &str) {
        for c in keys.chars() {
            let input = match c {
                '\x1b' => KeyInput::new(KeyCode::Esc),
                c if c.is_ascii_uppercase() => KeyInput::shift(c),
                c => KeyInput::new(c),
            };
            handler.on_event(input, state);
        }
    }

    struct Case {
        name: &'static str,
        text: &'static str,
        cursor: (usize, usize),
        keys: &'static str,
        want_text: &'static str,
        want_cursor: (usize, usize),
    }

    fn run_cases(cases: &[Case]) {
        use crate::{clipboard::InternalClipboard, Index2, Lines};

        for case in cases {
            let mut state = EditorState::new(Lines::from(case.text));
            state.set_clipboard(InternalClipboard::default());
            state.cursor = Index2::new(case.cursor.0, case.cursor.1);
            let mut handler = KeyEventHandler::default();

            type_keys(&mut handler, &mut state, case.keys);

            let want_cursor = Index2::new(case.want_cursor.0, case.want_cursor.1);
            assert_eq!(state.lines.to_string(), case.want_text, "{}", case.name);
            assert_eq!(state.cursor, want_cursor, "{}", case.name);
        }
    }

    #[test]
    fn test_delete_with_motion() {
        run_cases(&[
            Case {
                name: "dw deletes the word and its whitespace",
                text: "hello world",
                cursor: (0, 0),
                keys: "dw",
                want_text: "world",
                want_cursor: (0, 0),
            },
            Case {
                name: "dw on the only word keeps the empty line",
                text: "hello\nworld",
                cursor: (0, 0),
                keys: "dw",
                want_text: "\nworld",
                want_cursor: (0, 0),
            },
            Case {
                name: "dw stops at the end of the line",
                text: "foo bar\nbaz",
                cursor: (0, 4),
                keys: "dw",
                want_text: "foo \nbaz",
                want_cursor: (0, 3),
            },
            Case {
                name: "dw on an empty line deletes it",
                text: "a\n\nb",
                cursor: (1, 0),
                keys: "dw",
                want_text: "a\nb",
                want_cursor: (1, 0),
            },
            Case {
                name: "dw deletes whitespace at the end of the line",
                text: "foo  \nbar",
                cursor: (0, 0),
                keys: "dw",
                want_text: "\nbar",
                want_cursor: (0, 0),
            },
            Case {
                name: "db at the start of a line deletes the last word above",
                text: "foo bar\nbaz",
                cursor: (1, 0),
                keys: "db",
                want_text: "foo \nbaz",
                want_cursor: (0, 3),
            },
            Case {
                name: "db deletes back to the start of the word",
                text: "hello world",
                cursor: (0, 6),
                keys: "db",
                want_text: "world",
                want_cursor: (0, 0),
            },
            Case {
                name: "de keeps the whitespace after the word",
                text: "hello world",
                cursor: (0, 0),
                keys: "de",
                want_text: " world",
                want_cursor: (0, 0),
            },
            Case {
                name: "dW deletes the WORD",
                text: "foo.bar baz",
                cursor: (0, 0),
                keys: "dW",
                want_text: "baz",
                want_cursor: (0, 0),
            },
            Case {
                name: "dB deletes back to the start of the WORD",
                text: "foo.bar baz",
                cursor: (0, 8),
                keys: "dB",
                want_text: "baz",
                want_cursor: (0, 0),
            },
            Case {
                name: "dl deletes the last character of the line",
                text: "hello",
                cursor: (0, 4),
                keys: "dl",
                want_text: "hell",
                want_cursor: (0, 3),
            },
            Case {
                name: "dh deletes the character before the cursor",
                text: "hello",
                cursor: (0, 2),
                keys: "dh",
                want_text: "hllo",
                want_cursor: (0, 1),
            },
            Case {
                name: "d$ deletes to the end of the line",
                text: "hello world",
                cursor: (0, 3),
                keys: "d$",
                want_text: "hel",
                want_cursor: (0, 2),
            },
            Case {
                name: "d$ on an empty line does nothing",
                text: "\na",
                cursor: (0, 0),
                keys: "d$",
                want_text: "\na",
                want_cursor: (0, 0),
            },
            Case {
                name: "d0 deletes to the start of the line",
                text: "hello world",
                cursor: (0, 3),
                keys: "d0",
                want_text: "lo world",
                want_cursor: (0, 0),
            },
            Case {
                name: "d_ deletes to the first non-blank character",
                text: "  hello",
                cursor: (0, 4),
                keys: "d_",
                want_text: "  llo",
                want_cursor: (0, 2),
            },
            Case {
                name: "dj deletes the line and the one below",
                text: "a\nb\nc\nd",
                cursor: (1, 0),
                keys: "dj",
                want_text: "a\nd",
                want_cursor: (1, 0),
            },
            Case {
                name: "dk deletes the line and the one above",
                text: "a\nb\nc\nd",
                cursor: (2, 0),
                keys: "dk",
                want_text: "a\nd",
                want_cursor: (1, 0),
            },
            Case {
                name: "dj on the last line does nothing",
                text: "a\nb",
                cursor: (1, 0),
                keys: "dj",
                want_text: "a\nb",
                want_cursor: (1, 0),
            },
            Case {
                name: "dG deletes to the last line",
                text: "a\nb\nc",
                cursor: (1, 0),
                keys: "dG",
                want_text: "a",
                want_cursor: (0, 0),
            },
            Case {
                name: "dgg deletes to the first line",
                text: "a\nb\nc",
                cursor: (1, 0),
                keys: "dgg",
                want_text: "c",
                want_cursor: (0, 0),
            },
            Case {
                name: "d} deletes the rest of the paragraph",
                text: "a\n\nb\nc\n\nd",
                cursor: (2, 0),
                keys: "d}",
                want_text: "a\n\n\nd",
                want_cursor: (2, 0),
            },
            Case {
                name: "d} in the last paragraph deletes to the end",
                text: "x\n\na\nbc",
                cursor: (2, 0),
                keys: "d}",
                want_text: "x\n\n",
                want_cursor: (2, 0),
            },
            Case {
                name: "d% deletes to the matching bracket",
                text: "x(ab)y",
                cursor: (0, 1),
                keys: "d%",
                want_text: "xy",
                want_cursor: (0, 1),
            },
            Case {
                name: "d% without a bracket does nothing",
                text: "abc",
                cursor: (0, 1),
                keys: "d%",
                want_text: "abc",
                want_cursor: (0, 1),
            },
            Case {
                name: "diw on the only word keeps the empty line",
                text: "hello\nworld",
                cursor: (0, 2),
                keys: "diw",
                want_text: "\nworld",
                want_cursor: (0, 0),
            },
            Case {
                name: "di( deletes between the brackets",
                text: "f(a, b)",
                cursor: (0, 3),
                keys: "di(",
                want_text: "f()",
                want_cursor: (0, 2),
            },
        ]);
    }

    #[test]
    fn test_change_with_motion() {
        run_cases(&[
            Case {
                name: "cw keeps the whitespace after the word",
                text: "hello world",
                cursor: (0, 0),
                keys: "cwX\x1b",
                want_text: "X world",
                want_cursor: (0, 0),
            },
            Case {
                name: "cw on the last word appends at the end of the line",
                text: "one two",
                cursor: (0, 4),
                keys: "cwX\x1b",
                want_text: "one X",
                want_cursor: (0, 4),
            },
            Case {
                name: "c$ changes to the end of the line",
                text: "hello world",
                cursor: (0, 6),
                keys: "c$X\x1b",
                want_text: "hello X",
                want_cursor: (0, 6),
            },
            Case {
                name: "cc changes the whole line",
                text: "a\nhello\nb",
                cursor: (1, 2),
                keys: "ccX\x1b",
                want_text: "a\nX\nb",
                want_cursor: (1, 0),
            },
            Case {
                name: "ciw on the only word keeps the line",
                text: "hello\nworld",
                cursor: (0, 2),
                keys: "ciwX\x1b",
                want_text: "X\nworld",
                want_cursor: (0, 0),
            },
            Case {
                name: "ciw on an empty line enters insert mode",
                text: "a\n\nb",
                cursor: (1, 0),
                keys: "ciwX\x1b",
                want_text: "a\nX\nb",
                want_cursor: (1, 0),
            },
            Case {
                name: "cw on an empty line keeps the line",
                text: "a\n\nb",
                cursor: (1, 0),
                keys: "cwX\x1b",
                want_text: "a\nX\nb",
                want_cursor: (1, 0),
            },
            Case {
                name: "ci\" changes between the quotes",
                text: "say \"hi\" now",
                cursor: (0, 6),
                keys: "ci\"X\x1b",
                want_text: "say \"X\" now",
                want_cursor: (0, 5),
            },
        ]);
    }

    #[test]
    fn test_counts() {
        run_cases(&[
            Case {
                name: "3j moves three lines down",
                text: "a\nb\nc\nd\ne",
                cursor: (0, 0),
                keys: "3j",
                want_text: "a\nb\nc\nd\ne",
                want_cursor: (3, 0),
            },
            Case {
                name: "a count with a zero moves ten columns",
                text: "abcdefghijklmn",
                cursor: (0, 0),
                keys: "10l",
                want_text: "abcdefghijklmn",
                want_cursor: (0, 10),
            },
            Case {
                name: "0 without a count moves to the start of the line",
                text: "hello",
                cursor: (0, 3),
                keys: "0",
                want_text: "hello",
                want_cursor: (0, 0),
            },
            Case {
                name: "2w moves two words",
                text: "one two three",
                cursor: (0, 0),
                keys: "2w",
                want_text: "one two three",
                want_cursor: (0, 8),
            },
            Case {
                name: "3G moves to the third line",
                text: "a\nb\nc\nd",
                cursor: (0, 0),
                keys: "3G",
                want_text: "a\nb\nc\nd",
                want_cursor: (2, 0),
            },
            Case {
                name: "G without a count moves to the last line",
                text: "a\nb\nc\nd",
                cursor: (0, 0),
                keys: "G",
                want_text: "a\nb\nc\nd",
                want_cursor: (3, 0),
            },
            Case {
                name: "3x deletes three characters",
                text: "hello",
                cursor: (0, 0),
                keys: "3x",
                want_text: "lo",
                want_cursor: (0, 0),
            },
            Case {
                name: "5x stops at the end of the line",
                text: "abcdef",
                cursor: (0, 3),
                keys: "5x",
                want_text: "abc",
                want_cursor: (0, 2),
            },
            Case {
                name: "the count applies to one command only",
                text: "hello",
                cursor: (0, 0),
                keys: "2xx",
                want_text: "lo",
                want_cursor: (0, 0),
            },
            Case {
                name: "a key without a binding drops the count",
                text: "a\nb\nc\nd",
                cursor: (0, 0),
                keys: "3\x1bj",
                want_text: "a\nb\nc\nd",
                want_cursor: (1, 0),
            },
            Case {
                name: "a digit after f is the target, not a count",
                text: "a1b2",
                cursor: (0, 0),
                keys: "f2",
                want_text: "a1b2",
                want_cursor: (0, 3),
            },
            Case {
                name: "3dd deletes three lines",
                text: "a\nb\nc\nd",
                cursor: (0, 0),
                keys: "3dd",
                want_text: "d",
                want_cursor: (0, 0),
            },
            Case {
                name: "d2w deletes two words",
                text: "one two three",
                cursor: (0, 0),
                keys: "d2w",
                want_text: "three",
                want_cursor: (0, 0),
            },
            Case {
                name: "2dw deletes two words",
                text: "one two three",
                cursor: (0, 0),
                keys: "2dw",
                want_text: "three",
                want_cursor: (0, 0),
            },
            Case {
                name: "2d3w multiplies the counts",
                text: "a b c d e f g",
                cursor: (0, 0),
                keys: "2d3w",
                want_text: "g",
                want_cursor: (0, 0),
            },
            Case {
                name: "d2w continues on the next line",
                text: "foo\nbar baz",
                cursor: (0, 0),
                keys: "d2w",
                want_text: "baz",
                want_cursor: (0, 0),
            },
            Case {
                name: "d3w past the end of the text deletes to the end",
                text: "a b",
                cursor: (0, 0),
                keys: "d3w",
                want_text: "",
                want_cursor: (0, 0),
            },
            Case {
                name: "d2G deletes to the second line",
                text: "a\nb\nc\nd",
                cursor: (0, 0),
                keys: "d2G",
                want_text: "c\nd",
                want_cursor: (0, 0),
            },
            Case {
                name: "c2w keeps the whitespace after the second word",
                text: "one two three",
                cursor: (0, 0),
                keys: "c2wX\x1b",
                want_text: "X three",
                want_cursor: (0, 0),
            },
            Case {
                name: "dot repeats the count",
                text: "a b c d e",
                cursor: (0, 0),
                keys: "2dw.",
                want_text: "e",
                want_cursor: (0, 0),
            },
        ]);
    }

    #[test]
    fn test_yank_with_motion() {
        use crate::{clipboard::InternalClipboard, Index2, Lines};

        struct YankCase {
            name: &'static str,
            text: &'static str,
            cursor: (usize, usize),
            keys: &'static str,
            want_clipboard: &'static str,
            want_cursor: (usize, usize),
        }
        let cases = [
            YankCase {
                name: "yw copies the word and its whitespace",
                text: "hello world",
                cursor: (0, 0),
                keys: "yw",
                want_clipboard: "hello ",
                want_cursor: (0, 0),
            },
            YankCase {
                name: "yb moves to the start of the copied text",
                text: "hello world",
                cursor: (0, 6),
                keys: "yb",
                want_clipboard: "hello ",
                want_cursor: (0, 0),
            },
            YankCase {
                name: "y$ copies to the end of the line",
                text: "hello world",
                cursor: (0, 6),
                keys: "y$",
                want_clipboard: "world",
                want_cursor: (0, 6),
            },
            YankCase {
                name: "yiw copies the inner word",
                text: "foo bar",
                cursor: (0, 5),
                keys: "yiw",
                want_clipboard: "bar",
                want_cursor: (0, 4),
            },
            YankCase {
                name: "yy copies the line",
                text: "a\nhello",
                cursor: (1, 2),
                keys: "yy",
                want_clipboard: "\nhello",
                want_cursor: (1, 2),
            },
            YankCase {
                name: "2yy copies two lines",
                text: "a\nb\nc",
                cursor: (0, 0),
                keys: "2yy",
                want_clipboard: "\na\nb",
                want_cursor: (0, 0),
            },
            YankCase {
                name: "yk copies the line above and moves to it",
                text: "a\nb\nc",
                cursor: (1, 0),
                keys: "yk",
                want_clipboard: "\na\nb",
                want_cursor: (0, 0),
            },
        ];

        for case in cases {
            let mut state = EditorState::new(Lines::from(case.text));
            state.set_clipboard(InternalClipboard::default());
            state.cursor = Index2::new(case.cursor.0, case.cursor.1);
            let mut handler = KeyEventHandler::default();

            type_keys(&mut handler, &mut state, case.keys);

            let want_cursor = Index2::new(case.want_cursor.0, case.want_cursor.1);
            assert_eq!(state.lines.to_string(), case.text, "{}", case.name);
            assert_eq!(state.clip.get_text(), case.want_clipboard, "{}", case.name);
            assert_eq!(state.cursor, want_cursor, "{}", case.name);
        }
    }

    #[test]
    fn test_yank_is_not_repeated_by_dot() {
        use crate::{clipboard::InternalClipboard, Lines};

        let mut state = EditorState::new(Lines::from("a b c d"));
        state.set_clipboard(InternalClipboard::default());
        let mut handler = KeyEventHandler::default();

        type_keys(&mut handler, &mut state, "dwyw.");

        assert_eq!(state.lines.to_string(), "c d");
    }

    #[test]
    fn test_visual_count_extends_selection() {
        use crate::{Index2, Lines};

        let mut state = EditorState::new(Lines::from("a\nb\nc\nd"));
        let mut handler = KeyEventHandler::default();

        type_keys(&mut handler, &mut state, "v2j");

        assert_eq!(state.cursor, Index2::new(2, 0));
        assert_eq!(
            state.selection.map(|selection| selection.end),
            Some(Index2::new(2, 0))
        );
    }
}
