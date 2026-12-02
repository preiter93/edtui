use super::internal::InternalSpan;
use crate::syntect::{
    highlighting::{HighlightIterator, HighlightState, Highlighter, Theme, ThemeSet},
    parsing::{ParseState, Scope, ScopeStack, ScopeStackOp, SyntaxReference, SyntaxSet},
};
use crate::view::syntax_higlighting::SyntaxHighlighterError::{ExtensionNotFound, ThemeNotFound};
use crate::Lines;
use ratatui_core::style::{Color, Style};
use std::collections::BTreeMap;
use std::error::Error;
use std::fmt::{Display, Formatter};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::sync::Arc;
use std::sync::LazyLock;
use syntect::dumps::from_binary;

pub static THEME_SET: LazyLock<Arc<ThemeSet>> = LazyLock::new(|| Arc::new(load_default_themes()));

pub static SYNTAX_SET: LazyLock<Arc<SyntaxSet>> =
    LazyLock::new(|| Arc::new(SyntaxSet::load_defaults_newlines()));

fn load_default_themes() -> ThemeSet {
    from_binary(include_bytes!("../../assets/default.themedump"))
}

/// Syntax highlighter settings including theme and syntax.
#[derive(Clone)]
pub struct SyntaxHighlighter {
    theme: Theme,
    theme_set: Arc<ThemeSet>,
    syntax_ref: SyntaxReference,
    syntax_set: Arc<SyntaxSet>,
}

#[derive(Debug)]
pub enum SyntaxHighlighterError<'a> {
    ThemeNotFound(&'a str),
    ExtensionNotFound(&'a str),
}

impl SyntaxHighlighter {
    /// Creates a new [`SyntaxHighlighter`] with a given theme (e.g. "base16-ocean.dark")
    /// and an extension (e.g. "json").
    ///
    /// Syntax highlighting is currently highly experimental, and there might be breaking
    /// changes in the future.
    ///
    /// See [`Self::theme`] for a list of available themes.
    ///
    /// ## Example
    ///
    /// ```
    /// use edtui::SyntaxHighlighter;
    ///
    /// let syntax_highlighter = SyntaxHighlighter::new("dracula", "rs");
    /// ```
    ///
    /// # Errors
    /// - theme cannot be found
    /// - extension cannot be found
    pub fn new<'c>(theme: &'c str, extension: &'c str) -> Result<Self, SyntaxHighlighterError<'c>> {
        let theme_set = THEME_SET.clone();
        let syntax_set = SYNTAX_SET.clone();

        let theme = match theme_set.themes.get(theme) {
            Some(v) => v.clone(),
            None => return Err(ThemeNotFound(theme)),
        };

        let syntax_ref = match syntax_set.find_syntax_by_extension(extension) {
            Some(v) => v.clone(),
            None => return Err(ExtensionNotFound(extension)),
        };

        Ok(Self {
            theme,
            theme_set,
            syntax_ref,
            syntax_set,
        })
    }

    /// Creates a new [`SyntaxHighlighter`] with a given custom given `Theme` and `SyntaxReference`
    ///
    /// Syntax highlighting is currently highly experimental, and there might be breaking
    /// changes in the future.
    ///
    /// ## Example
    ///
    /// ```
    /// use syntect::highlighting::Theme;
    /// use syntect::parsing::{SyntaxDefinition, SyntaxSetBuilder};
    /// use edtui::SyntaxHighlighter;
    /// use edtui::{THEME_SET, SYNTAX_SET};
    ///
    /// let theme = Theme::default(); // My custom theme
    /// let mut syntax_set_builder = SyntaxSetBuilder::new(); // My custom syntax set builder
    /// syntax_set_builder.add_plain_text_syntax(); // Add your syntax
    /// let syntax_set = syntax_set_builder.build(); // My custom syntax set
    /// let syntax_ref = syntax_set.syntaxes().first().unwrap().clone(); // My custom syntax reference
    /// let syntax_highlighter = SyntaxHighlighter::with_sets(theme, THEME_SET.clone(), syntax_ref, SYNTAX_SET.clone());
    /// ```
    #[must_use]
    pub fn with_sets(
        theme: Theme,
        theme_set: Arc<ThemeSet>,
        syntax_ref: SyntaxReference,
        syntax_set: Arc<SyntaxSet>,
    ) -> SyntaxHighlighter {
        Self {
            theme,
            theme_set,
            syntax_ref,
            syntax_set,
        }
    }

    /// Set a custom theme. If you would like to use a predefined
    /// theme use [`theme_by_name`].
    #[must_use]
    pub fn custom_theme(mut self, theme: Theme) -> Self {
        self.theme = theme;
        self
    }

    /// Set a custom theme. If you would like to use a predefined
    /// theme use [`theme_by_name`].
    #[must_use]
    pub fn custom_syntax_ref(mut self, syntax_ref: SyntaxReference) -> Self {
        self.syntax_ref = syntax_ref;
        self
    }

    /// Set a theme by name, e.g. , e.g. "base16-ocean.dark".
    ///
    /// # Available themes
    /// "`1337`"
    /// "`OneHalfDark`"
    /// "`OneHalfLight`"
    /// "`Tomorrow`"
    /// "`agola-dark`"
    /// "`ascetic-white`"
    /// "`axar`"
    /// "`ayu-dark`"
    /// "`ayu-light`"
    /// "`ayu-mirage`"
    /// "`base16-atelierdune-light`"
    /// "`base16-ocean-dark`"
    /// "`base16-ocean-light`"
    /// "`bbedit`"
    /// "`boron`"
    /// "`charcoal`"
    /// "`cheerfully-light`"
    /// "`classic-modified`"
    /// "`demain`"
    /// "`dimmed-fluid`"
    /// "`dracula`"
    /// "`gray-matter-dark`"
    /// "`green`"
    /// "`gruvbox-dark`"
    /// "`gruvbox-light`"
    /// "`idle`"
    /// "`inspired-github`"
    /// "`ir-white`"
    /// "`kronuz`"
    /// "`material-dark`"
    /// "`material-light`"
    /// "`monokai`"
    /// "`nord`"
    /// "`nyx-bold`"
    /// "`one-dark`"
    /// "`railsbase16-green-screen-dark`"
    /// "`solarized-dark`"
    /// "`solarized-light`"
    /// "`subway-madrid`"
    /// "`subway-moscow`"
    /// "`two-dark`"
    /// "`visual-studio-dark`"
    /// "`zenburn`"
    ///
    /// # Errors
    /// - theme cannot be found
    pub fn theme(mut self, theme: &'_ str) -> Result<Self, SyntaxHighlighterError<'_>> {
        let theme = match self.theme_set.themes.get(theme) {
            Some(v) => v.clone(),
            None => return Err(ThemeNotFound(theme)),
        };

        self.theme = theme;

        Ok(self)
    }

    /// Set the active extension for syntax highlighting, e.g. "json".
    pub(crate) fn extension(
        mut self,
        extension: &'_ str,
    ) -> Result<Self, SyntaxHighlighterError<'_>> {
        let syntax_ref = match self.syntax_set.find_syntax_by_extension(extension) {
            Some(v) => v.clone(),
            None => return Err(ExtensionNotFound(extension)),
        };

        self.syntax_ref = syntax_ref;

        Ok(self)
    }
}

type Operations = Vec<(usize, ScopeStackOp)>;

pub(super) struct LineHighlighter<'a> {
    highlighter: Highlighter<'a>,
    highlight_state: HighlightState,
    operations: std::vec::IntoIter<Operations>,
}

impl<'a> LineHighlighter<'a> {
    fn new(syntax: &'a SyntaxHighlighter, scopes: ScopeStack, operations: Vec<Operations>) -> Self {
        let highlighter = Highlighter::new(&syntax.theme);
        let highlight_state = HighlightState::new(&highlighter, scopes);
        Self {
            highlighter,
            highlight_state,
            operations: operations.into_iter(),
        }
    }

    pub(super) fn highlight_line(&mut self, line: &[char]) -> Vec<InternalSpan> {
        let line = with_newline(line);
        let operations = self.operations.next().unwrap_or_default();

        HighlightIterator::new(
            &mut self.highlight_state,
            &operations,
            &line,
            &self.highlighter,
        )
        .map(|(style, text)| (style, text.trim_end_matches('\n')))
        .filter(|(_, text)| !text.is_empty())
        .map(|(style, text)| InternalSpan::new(text.to_string(), &to_ratatui_style(style)))
        .collect()
    }
}

const CHECKPOINT_INTERVAL: usize = 100;

const MAX_PARSED_LINES_PER_RENDER: usize = 500;

#[derive(Clone, Default)]
pub(crate) struct HighlightCache {
    syntax: Option<Scope>,
    line_hashes: Vec<u64>,
    checkpoints: Vec<ParserState>,
    recent_rows: BTreeMap<usize, ParsedRow>,
}

#[derive(Clone)]
struct ParsedRow {
    operations: Operations,
    state_after: ParserState,
}

impl HighlightCache {
    fn new(syntax: &SyntaxHighlighter) -> Self {
        Self {
            syntax: Some(syntax.syntax_ref.scope),
            line_hashes: Vec::new(),
            checkpoints: vec![ParserState::new(&syntax.syntax_ref)],
            recent_rows: BTreeMap::new(),
        }
    }

    pub(super) fn line_highlighter<'a>(
        &mut self,
        rows: Range<usize>,
        lines: &Lines,
        syntax: &'a SyntaxHighlighter,
    ) -> LineHighlighter<'a> {
        if self.syntax != Some(syntax.syntax_ref.scope) {
            *self = Self::new(syntax);
        }
        if let Some(changed_row) = self.first_changed_row(rows.end, lines) {
            self.forget_from(changed_row);
        }

        let (start_row, mut parser_state) = self.latest_state_before(rows.start);
        let end_row = rows.start.min(start_row + MAX_PARSED_LINES_PER_RENDER);
        for (row, line) in lines.iter_row().enumerate().take(end_row).skip(start_row) {
            self.parse_row(row, line, &mut parser_state, syntax);
        }

        let kept_rows = rows.start.saturating_sub(CHECKPOINT_INTERVAL)..rows.end;
        self.recent_rows.retain(|row, _| kept_rows.contains(row));

        if end_row < rows.start {
            return uncached_line_highlighter(rows, lines, syntax);
        }

        let scopes = parser_state.scopes.clone();
        let operations = lines
            .iter_row()
            .enumerate()
            .take(rows.end)
            .skip(rows.start)
            .map(|(row, line)| self.parse_row(row, line, &mut parser_state, syntax))
            .collect();
        LineHighlighter::new(syntax, scopes, operations)
    }

    fn latest_state_before(&self, row: usize) -> (usize, ParserState) {
        let checkpoint = (row / CHECKPOINT_INTERVAL).min(self.checkpoints.len() - 1);
        let checkpoint_row = checkpoint * CHECKPOINT_INTERVAL;

        match self.recent_rows.range(..row).next_back() {
            Some((&recent_row, parsed_row)) if recent_row + 1 > checkpoint_row => {
                (recent_row + 1, parsed_row.state_after.clone())
            }
            _ => (checkpoint_row, self.checkpoints[checkpoint].clone()),
        }
    }

    fn parse_row(
        &mut self,
        row: usize,
        line: &[char],
        parser_state: &mut ParserState,
        syntax: &SyntaxHighlighter,
    ) -> Operations {
        if let Some(parsed_row) = self.recent_rows.get(&row) {
            *parser_state = parsed_row.state_after.clone();
            return parsed_row.operations.clone();
        }

        let operations = parser_state.parse_line(line, &syntax.syntax_set);
        self.remember(row, line, parser_state);
        self.recent_rows.insert(
            row,
            ParsedRow {
                operations: operations.clone(),
                state_after: parser_state.clone(),
            },
        );
        operations
    }

    fn first_changed_row(&self, row: usize, lines: &Lines) -> Option<usize> {
        lines
            .iter_row()
            .take(row)
            .zip(&self.line_hashes)
            .position(|(line, hash)| hash_line(line) != *hash)
    }

    fn forget_from(&mut self, row: usize) {
        self.line_hashes.truncate(row);
        self.checkpoints.truncate(row / CHECKPOINT_INTERVAL + 1);
        self.recent_rows.split_off(&row);
    }

    fn remember(&mut self, row: usize, line: &[char], state_after_line: &ParserState) {
        if row < self.line_hashes.len() {
            return;
        }

        self.line_hashes.push(hash_line(line));
        if self.line_hashes.len().is_multiple_of(CHECKPOINT_INTERVAL) {
            self.checkpoints.push(state_after_line.clone());
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct ParserState {
    parse: ParseState,
    scopes: ScopeStack,
}

impl ParserState {
    fn new(syntax: &SyntaxReference) -> Self {
        Self {
            parse: ParseState::new(syntax),
            scopes: ScopeStack::new(),
        }
    }

    fn parse_line(&mut self, line: &[char], syntax_set: &SyntaxSet) -> Operations {
        let Ok(operations) = self.parse.parse_line(&with_newline(line), syntax_set) else {
            return Vec::new();
        };
        for (_, operation) in &operations {
            let _ = self.scopes.apply(operation);
        }
        operations
    }
}

fn uncached_line_highlighter<'a>(
    rows: Range<usize>,
    lines: &Lines,
    syntax: &'a SyntaxHighlighter,
) -> LineHighlighter<'a> {
    let mut parser_state = ParserState::new(&syntax.syntax_ref);
    let operations = lines
        .iter_row()
        .take(rows.end)
        .skip(rows.start)
        .map(|line| parser_state.parse_line(line, &syntax.syntax_set))
        .collect();
    LineHighlighter::new(syntax, ScopeStack::new(), operations)
}

fn hash_line(line: &[char]) -> u64 {
    let mut hasher = DefaultHasher::new();
    line.hash(&mut hasher);
    hasher.finish()
}

fn with_newline(line: &[char]) -> String {
    line.iter().chain(['\n'].iter()).collect()
}

fn to_ratatui_style(style: syntect::highlighting::Style) -> Style {
    let color = style.foreground;
    Style::default().fg(Color::Rgb(color.r, color.g, color.b))
}

impl Display for SyntaxHighlighterError<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            ThemeNotFound(theme) => write!(f, "Could not find theme {theme}"),
            ExtensionNotFound(extension) => write!(f, "Could not find extension {extension}"),
        }
    }
}

impl Error for SyntaxHighlighterError<'_> {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Index2;

    fn parsed_rows(line_highlighter: LineHighlighter) -> (HighlightState, Vec<Operations>) {
        (
            line_highlighter.highlight_state,
            line_highlighter.operations.collect(),
        )
    }

    #[test]
    fn test_cached_rows_match_fresh_parse() {
        // given
        let block =
            "fn main() {\n    /* a comment\n    over lines */\n    let s = \"a\n    string\";\n}\n";
        let mut lines = Lines::from(block.repeat(60).as_str());
        let syntax = SyntaxHighlighter::new("dracula", "rs").unwrap();
        let mut cache = HighlightCache::default();

        let scroll_down = (0..lines.len()).step_by(50).map(|row| (row, None));
        let scroll_up = (0..lines.len()).rev().step_by(50).map(|row| (row, None));
        let scroll_by_one = (120..140).chain((100..120).rev()).map(|row| (row, None));
        let edit_above_view = [(150, Some(Index2::new(10, 0)))];
        let edit_in_view = [(150, Some(Index2::new(155, 0)))];
        let steps = scroll_down
            .chain(scroll_up)
            .chain(scroll_by_one)
            .chain(edit_above_view)
            .chain(edit_in_view);

        for (row, edit) in steps {
            // when
            if let Some(index) = edit {
                lines.insert(index, '"');
            }
            let cached = cache.line_highlighter(row..row + 10, &lines, &syntax);
            let fresh = HighlightCache::default().line_highlighter(row..row + 10, &lines, &syntax);

            // then
            assert_eq!(parsed_rows(cached), parsed_rows(fresh), "row {row}");
        }
    }
}
