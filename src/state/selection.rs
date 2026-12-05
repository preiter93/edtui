use std::cmp::Ordering;

use jagged::index::RowIndex;

use crate::{Index2, Lines};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    pub start: Index2,
    pub end: Index2,
    pub line_mode: bool,
    pub anchor: Option<Index2>,
}

impl Selection {
    #[must_use]
    pub fn new(start: Index2, end: Index2) -> Self {
        Self {
            start,
            end,
            line_mode: false,
            anchor: None,
        }
    }

    pub fn line_mode(mut self) -> Self {
        self.line_mode = true;
        self.anchor = Some(self.start);
        self
    }

    #[must_use]
    pub fn contains(&self, pos: &Index2) -> bool {
        if self.line_mode {
            return self.contains_row(pos.row);
        }

        let (start, end) = if self.start < self.end {
            (&self.start, &self.end)
        } else {
            (&self.end, &self.start)
        };
        let (st_row, st_col) = (start.row, start.col);
        let (en_row, en_col) = (end.row, end.col);

        match (pos.row, pos.col) {
            (line, _) if line > st_row && line < en_row => true,
            (line, column) if line > st_row && line == en_row => column <= en_col,
            (line, column) if line == st_row && line < en_row => column >= st_col,
            (line, column) if line == st_row && line == en_row => {
                column <= en_col && column >= st_col
            }
            _ => false,
        }
    }

    #[must_use]
    pub fn contains_row(&self, row_index: usize) -> bool {
        let (start_row, end_row) = if self.start.row < self.end.row {
            (self.start.row, self.end.row)
        } else {
            (self.end.row, self.start.row)
        };

        row_index >= start_row && row_index <= end_row
    }

    #[must_use]
    pub fn start(&self) -> Index2 {
        if self.is_reversed() {
            return self.end;
        }
        self.start
    }

    #[must_use]
    pub fn end(&self) -> Index2 {
        if self.is_reversed() {
            return self.start;
        }
        self.end
    }

    #[must_use]
    fn is_reversed(&self) -> bool {
        self.start.row > self.end.row
            || self.start.row == self.end.row && self.start.col > self.end.col
    }

    fn reverse(&mut self) {
        (self.start, self.end) = (self.end, self.start);
    }

    /// Copies a selection from `Lines`.
    #[must_use]
    pub fn copy_from(&self, lines: &Lines) -> Lines {
        if self.line_mode {
            let mut st = self.start();
            let mut en = self.end();
            st.col = 0;
            en.col = lines.last_col_index(en.row);

            let mut lines = lines.copy_range(st..=en);
            lines.insert(RowIndex::new(0), vec![]);

            return lines;
        }

        lines.copy_range(self.start()..=self.end())
    }

    /// Extracts a selection from `Lines`.
    #[must_use]
    pub fn extract_from(&self, lines: &mut Lines) -> Lines {
        if self.line_mode {
            let st = Index2::new(self.start().row, 0);
            let en = Index2::new(self.end().row, lines.last_col_index(self.end().row));

            let mut lines = lines.extract(st..=en);
            lines.insert(RowIndex::new(0), vec![]);

            return lines;
        }

        let (start, end) = (self.start(), self.end());
        let rows_before = lines.len();
        let includes_line_break = end.col >= lines.len_col(end.row).unwrap_or_default();
        let extracted = lines.extract(start..=end);

        // Extracting every character of a row removes the row, but without its
        // line break the selection should leave an empty row behind.
        let rows_removed = rows_before - lines.len();
        if !includes_line_break && rows_removed > end.row - start.row {
            lines.insert(RowIndex::new(start.row), vec![]);
        }
        extracted
    }

    /// Returns the start and end column of the selection in the given row.
    /// If the selection does not intersect with the row, the function returns None.
    #[must_use]
    pub(crate) fn get_selected_columns_in_row(
        &self,
        row_index: usize,
        row_len: usize,
    ) -> Option<(usize, usize)> {
        let (start, end) = (self.start(), self.end());

        let start_col = match start.row.cmp(&row_index) {
            Ordering::Less => 0,
            Ordering::Greater => return None,
            Ordering::Equal => start.col.min(row_len),
        };

        let end_col = match end.row.cmp(&row_index) {
            Ordering::Less => return None,
            Ordering::Greater => row_len,
            Ordering::Equal => end.col.min(row_len),
        };

        Some((start_col, end_col))
    }
}

/// Set the selections end positions
pub(crate) fn set_selection(selection: &mut Option<Selection>, index: Index2) {
    if let Some(selection) = selection {
        selection.end = index;
    }
}

/// Set the selection end position with line mode aware handling
pub(crate) fn set_selection_with_lines(
    selection: &mut Option<Selection>,
    index: Index2,
    lines: &crate::Lines,
) {
    if let Some(sel) = selection {
        if sel.line_mode {
            let anchor_row = sel.anchor.map_or(sel.start.row, |a| a.row);
            let cursor_row = index.row;

            let (top_row, bottom_row) = if anchor_row <= cursor_row {
                (anchor_row, cursor_row)
            } else {
                (cursor_row, anchor_row)
            };

            sel.start = Index2::new(top_row, 0);
            let end_col = lines.len_col(bottom_row).unwrap_or(0).saturating_sub(1);
            sel.end = Index2::new(bottom_row, end_col);
        } else {
            sel.end = index;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn test_data() -> Lines {
        Lines::from("Hello\nWorld")
    }

    #[test]
    fn test_copy_from() {
        let data = test_data();
        let selection = Selection::new(Index2::new(0, 3), Index2::new(1, 1));

        assert_eq!(selection.copy_from(&data), Lines::from("lo\nWo"));
    }

    #[test]
    fn test_copy_from_out_of_bounds() {
        let data = test_data();
        let selection = Selection::new(Index2::new(0, 5), Index2::new(1, 1));

        assert_eq!(selection.copy_from(&data), Lines::from("\nWo"));
    }

    #[test]
    fn test_extract_from() {
        struct Case {
            name: &'static str,
            text: &'static str,
            start: Index2,
            end: Index2,
            want_left: &'static str,
            want_extracted: &'static str,
        }
        let cases = [
            Case {
                name: "part of a row",
                text: "hello",
                start: Index2::new(0, 1),
                end: Index2::new(0, 2),
                want_left: "hlo",
                want_extracted: "el",
            },
            Case {
                name: "whole row keeps an empty row",
                text: "a\nhello\nb",
                start: Index2::new(1, 0),
                end: Index2::new(1, 4),
                want_left: "a\n\nb",
                want_extracted: "hello",
            },
            Case {
                name: "only row keeps an empty row",
                text: "hello",
                start: Index2::new(0, 0),
                end: Index2::new(0, 4),
                want_left: "",
                want_extracted: "hello",
            },
            Case {
                name: "whole rows across lines keep an empty row",
                text: "hello\nworld\n!",
                start: Index2::new(0, 0),
                end: Index2::new(1, 4),
                want_left: "\n!",
                want_extracted: "hello\nworld",
            },
            Case {
                name: "row with its line break is removed",
                text: "hello\nworld",
                start: Index2::new(0, 0),
                end: Index2::new(0, 5),
                want_left: "world",
                want_extracted: "hello",
            },
        ];

        for case in cases {
            let mut lines = Lines::from(case.text);
            let extracted = Selection::new(case.start, case.end).extract_from(&mut lines);
            assert_eq!(lines.to_string(), case.want_left, "{}", case.name);
            assert_eq!(extracted.to_string(), case.want_extracted, "{}", case.name);
        }
    }

    #[test]
    fn test_selection_columns_in_row() {
        // given
        let selection = Selection::new(Index2::new(0, 2), Index2::new(1, 1));

        // when
        let selection_columns = selection.get_selected_columns_in_row(0, 5);

        // then
        assert_eq!(selection_columns, Some((2, 5)));

        // when
        let selection = Selection::new(Index2::new(1, 2), Index2::new(1, 1));
        let selection_columns = selection.get_selected_columns_in_row(0, 5);

        // then
        assert_eq!(selection_columns, None);
    }
}
