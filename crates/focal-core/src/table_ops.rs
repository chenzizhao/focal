//! Pure, UI-free table operations and cell-navigation transitions.

use crate::analysis::{Analysis, ColumnAlignment};
use crate::editing::Change;
use crate::table::TableModel;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableOpKind {
    InsertRowAbove,
    InsertRowBelow,
    DeleteRow,
    InsertColumnLeft,
    InsertColumnRight,
    DeleteColumn,
    AlignLeft,
    AlignCenter,
    AlignRight,
    AlignNone,
    MoveRowUp,
    MoveRowDown,
    MoveColumnLeft,
    MoveColumnRight,
    /// Move the row to this index, from a drag.
    MoveRowTo(usize),
    /// Move the column to this index, from a drag.
    MoveColumnTo(usize),
    EditAsMarkdown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellPos {
    pub table: usize,
    pub row: usize,
    pub column: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CellMove {
    Edit(CellPos),
    Leave { caret: usize },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TableOpResult {
    EditAsMarkdown {
        table: usize,
        caret: usize,
    },
    Updated {
        change: Option<Change>,
        focus: CellPos,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellDirection {
    Next,
    Previous,
    Below,
    Up,
    Down,
    Exit,
}

/// Replaces a single cell's contents in the table, returning `None` if the
/// table or cell is invalid or the value is unchanged.
pub fn set_cell(analysis: &Analysis, text: &str, pos: CellPos, value: &str) -> Option<Change> {
    let mut model = TableModel::from_analysis(analysis, text, pos.table)?;
    if pos.row >= model.rows.len() || pos.column >= model.column_count() {
        return None;
    }
    if model.cell(pos.row, pos.column) == value {
        return None;
    }
    model.set_cell(pos.row, pos.column, value);
    model.replace(analysis, text, pos.table)
}

/// Applies a structural, alignment, or mode operation to a table and computes
/// the resulting edit and next focus position.
pub fn apply_op(
    analysis: &Analysis,
    text: &str,
    pos: CellPos,
    op: TableOpKind,
) -> Option<TableOpResult> {
    use TableOpKind::*;

    if op == EditAsMarkdown {
        let caret = analysis.tables.get(pos.table)?.range.start;
        return Some(TableOpResult::EditAsMarkdown {
            table: pos.table,
            caret,
        });
    }

    let mut model = TableModel::from_analysis(analysis, text, pos.table)?;
    let (mut row, mut column) = (pos.row, pos.column);
    match op {
        InsertRowAbove => model.insert_row(row.max(1)),
        InsertRowBelow => {
            model.insert_row(row + 1);
            row += 1;
        }
        DeleteRow => {
            model.delete_row(row);
            row = row.saturating_sub(1).max(usize::from(model.rows.len() > 1));
        }
        InsertColumnLeft => model.insert_column(column),
        InsertColumnRight => {
            model.insert_column(column + 1);
            column += 1;
        }
        DeleteColumn => {
            model.delete_column(column);
            column = column.min(model.column_count().saturating_sub(1));
        }
        AlignLeft => model.set_alignment(column, ColumnAlignment::Left),
        AlignCenter => model.set_alignment(column, ColumnAlignment::Center),
        AlignRight => model.set_alignment(column, ColumnAlignment::Right),
        AlignNone => model.set_alignment(column, ColumnAlignment::None),
        MoveRowUp => {
            model.move_row(row, row.saturating_sub(1));
            row = row.saturating_sub(1).max(1);
        }
        MoveRowDown => {
            model.move_row(row, row + 1);
            row = (row + 1).min(model.rows.len().saturating_sub(1));
        }
        MoveColumnLeft => {
            model.move_column(column, column.saturating_sub(1));
            column = column.saturating_sub(1);
        }
        MoveColumnRight => {
            model.move_column(column, column + 1);
            column = (column + 1).min(model.column_count().saturating_sub(1));
        }
        MoveRowTo(to) => {
            model.move_row(row, to);
            row = to.clamp(1, model.rows.len().saturating_sub(1).max(1));
        }
        MoveColumnTo(to) => {
            model.move_column(column, to);
            column = to.min(model.column_count().saturating_sub(1));
        }
        EditAsMarkdown => {}
    }

    let change = model.replace(analysis, text, pos.table);
    Some(TableOpResult::Updated {
        change,
        focus: CellPos {
            table: pos.table,
            row,
            column,
        },
    })
}

fn append_row_move(
    analysis: &Analysis,
    text: &str,
    model: &mut TableModel,
    target: CellPos,
) -> Option<(Option<Change>, CellMove)> {
    model.insert_row(target.row);
    let change = model.replace(analysis, text, target.table)?;
    Some((Some(change), CellMove::Edit(target)))
}

/// Computes the next cell or exit caret for a navigation command, appending a
/// new row when `Next` leaves the last cell or `Below` leaves the last row.
pub fn navigate_cell(
    analysis: &Analysis,
    text: &str,
    pos: CellPos,
    dir: CellDirection,
) -> Option<(Option<Change>, CellMove)> {
    if dir == CellDirection::Exit {
        let caret = analysis.tables.get(pos.table)?.range.end;
        return Some((None, CellMove::Leave { caret }));
    }

    let mut model = TableModel::from_analysis(analysis, text, pos.table)?;
    let move_to = |row, column| Some((None, CellMove::Edit(CellPos { row, column, ..pos })));

    match dir {
        CellDirection::Next => {
            if pos.column + 1 < model.column_count() {
                move_to(pos.row, pos.column + 1)
            } else if pos.row + 1 < model.rows.len() {
                move_to(pos.row + 1, 0)
            } else {
                append_row_move(
                    analysis,
                    text,
                    &mut model,
                    CellPos {
                        row: pos.row + 1,
                        column: 0,
                        ..pos
                    },
                )
            }
        }
        CellDirection::Previous => {
            if pos.column > 0 {
                move_to(pos.row, pos.column - 1)
            } else if pos.row > 0 {
                move_to(pos.row - 1, model.column_count().saturating_sub(1))
            } else {
                None
            }
        }
        CellDirection::Below => {
            if pos.row + 1 < model.rows.len() {
                move_to(pos.row + 1, pos.column)
            } else {
                append_row_move(
                    analysis,
                    text,
                    &mut model,
                    CellPos {
                        row: pos.row + 1,
                        ..pos
                    },
                )
            }
        }
        CellDirection::Up => {
            if pos.row > 0 {
                move_to(pos.row - 1, pos.column)
            } else {
                let first = analysis.tables.get(pos.table)?.lines.start;
                let caret = if first > 0 {
                    analysis.content_range(first - 1).end
                } else {
                    0
                };
                Some((None, CellMove::Leave { caret }))
            }
        }
        CellDirection::Down => {
            if pos.row + 1 < model.rows.len() {
                move_to(pos.row + 1, pos.column)
            } else {
                let after = analysis.tables.get(pos.table)?.lines.end;
                let caret = if after < analysis.line_count() {
                    analysis.content_range(after).start
                } else {
                    text.len()
                };
                Some((None, CellMove::Leave { caret }))
            }
        }
        CellDirection::Exit => unreachable!(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::analyze;

    const SAMPLE: &str = "| a | b |\n|---|---|\n| 1 | 2 |\n| 3 | 4 |\n";

    fn pos(row: usize, column: usize) -> CellPos {
        CellPos {
            table: 0,
            row,
            column,
        }
    }

    fn apply_change(text: &str, change: &Change) -> String {
        let mut out = text.to_owned();
        out.replace_range(change.range.clone(), &change.text);
        out
    }

    fn run_op(text: &str, at: CellPos, op: TableOpKind) -> (TableModel, CellPos) {
        let analysis = analyze(text);
        let TableOpResult::Updated { change, focus } = apply_op(&analysis, text, at, op).unwrap()
        else {
            panic!("expected Updated");
        };
        let next = apply_change(text, &change.unwrap());
        let next_analysis = analyze(&next);
        let model = TableModel::from_analysis(&next_analysis, &next, 0).unwrap();
        (model, focus)
    }

    #[test]
    fn set_cell_updates_and_skips_unchanged_or_invalid() {
        let analysis = analyze(SAMPLE);
        assert_eq!(set_cell(&analysis, SAMPLE, pos(1, 0), "1"), None);
        assert_eq!(
            set_cell(
                &analysis,
                SAMPLE,
                CellPos {
                    table: 5,
                    row: 0,
                    column: 0
                },
                "x"
            ),
            None
        );
        assert_eq!(set_cell(&analysis, SAMPLE, pos(9, 0), "x"), None);
        assert_eq!(set_cell(&analysis, SAMPLE, pos(0, 9), "x"), None);

        let change = set_cell(&analysis, SAMPLE, pos(1, 1), "22").unwrap();
        let updated = apply_change(SAMPLE, &change);
        let model = TableModel::from_analysis(&analyze(&updated), &updated, 0).unwrap();
        assert_eq!(model.cell(1, 1), "22");
    }

    #[test]
    fn apply_op_invalid_table_returns_none() {
        let analysis = analyze(SAMPLE);
        let bad = CellPos {
            table: 2,
            row: 0,
            column: 0,
        };
        assert_eq!(
            apply_op(&analysis, SAMPLE, bad, TableOpKind::InsertRowBelow),
            None
        );
        assert_eq!(
            apply_op(&analysis, SAMPLE, bad, TableOpKind::EditAsMarkdown),
            None
        );
    }

    #[test]
    fn apply_op_row_operations() {
        let (m, focus) = run_op(SAMPLE, pos(2, 1), TableOpKind::InsertRowAbove);
        assert_eq!(m.rows.len(), 4);
        assert_eq!(m.rows[2], ["", ""]);
        assert_eq!(focus, pos(2, 1));

        // InsertRowAbove from header inserts at row 1 and keeps focus row 0.
        let (m, focus) = run_op(SAMPLE, pos(0, 0), TableOpKind::InsertRowAbove);
        assert_eq!(m.rows[1], ["", ""]);
        assert_eq!(focus, pos(0, 0));

        let (m, focus) = run_op(SAMPLE, pos(1, 0), TableOpKind::InsertRowBelow);
        assert_eq!(m.rows.len(), 4);
        assert_eq!(m.rows[2], ["", ""]);
        assert_eq!(focus, pos(2, 0));

        let (m, focus) = run_op(SAMPLE, pos(2, 1), TableOpKind::DeleteRow);
        assert_eq!(m.rows, [vec!["a", "b"], vec!["1", "2"]]);
        assert_eq!(focus, pos(1, 1));

        // Deleting the last body row moves focus to the header (row 0).
        let single_body = "| a | b |\n|---|---|\n| 1 | 2 |\n";
        let (m, focus) = run_op(single_body, pos(1, 0), TableOpKind::DeleteRow);
        assert_eq!(m.rows, [vec!["a", "b"]]);
        assert_eq!(focus, pos(0, 0));
    }

    #[test]
    fn apply_op_column_operations() {
        let (m, focus) = run_op(SAMPLE, pos(1, 1), TableOpKind::InsertColumnLeft);
        assert_eq!(m.rows[0], ["a", "", "b"]);
        assert_eq!(focus, pos(1, 1));

        let (m, focus) = run_op(SAMPLE, pos(1, 0), TableOpKind::InsertColumnRight);
        assert_eq!(m.rows[0], ["a", "", "b"]);
        assert_eq!(focus, pos(1, 1));

        let (m, focus) = run_op(SAMPLE, pos(1, 1), TableOpKind::DeleteColumn);
        assert_eq!(m.rows[0], ["a"]);
        assert_eq!(focus, pos(1, 0));
    }

    #[test]
    fn apply_op_alignments() {
        for (op, expected) in [
            (TableOpKind::AlignLeft, ColumnAlignment::Left),
            (TableOpKind::AlignCenter, ColumnAlignment::Center),
            (TableOpKind::AlignRight, ColumnAlignment::Right),
            (TableOpKind::AlignNone, ColumnAlignment::None),
        ] {
            let (m, focus) = run_op(SAMPLE, pos(0, 1), op);
            assert_eq!(m.alignments[1], expected);
            assert_eq!(focus, pos(0, 1));
        }
    }

    #[test]
    fn apply_op_moves_and_clamping() {
        let (m, focus) = run_op(SAMPLE, pos(2, 0), TableOpKind::MoveRowUp);
        assert_eq!(m.rows[1], ["3", "4"]);
        assert_eq!(focus, pos(1, 0));

        // MoveRowUp from row 1 stays at row 1.
        let (m, focus) = run_op(SAMPLE, pos(1, 0), TableOpKind::MoveRowUp);
        assert_eq!(m.rows[1], ["1", "2"]);
        assert_eq!(focus, pos(1, 0));

        let (m, focus) = run_op(SAMPLE, pos(1, 0), TableOpKind::MoveRowDown);
        assert_eq!(m.rows[2], ["1", "2"]);
        assert_eq!(focus, pos(2, 0));

        // MoveRowDown from last row clamps at last row.
        let (m, focus) = run_op(SAMPLE, pos(2, 0), TableOpKind::MoveRowDown);
        assert_eq!(m.rows[2], ["3", "4"]);
        assert_eq!(focus, pos(2, 0));

        let (m, focus) = run_op(SAMPLE, pos(1, 1), TableOpKind::MoveColumnLeft);
        assert_eq!(m.rows[0], ["b", "a"]);
        assert_eq!(focus, pos(1, 0));

        let (m, focus) = run_op(SAMPLE, pos(1, 0), TableOpKind::MoveColumnRight);
        assert_eq!(m.rows[0], ["b", "a"]);
        assert_eq!(focus, pos(1, 1));

        let (m, focus) = run_op(SAMPLE, pos(2, 0), TableOpKind::MoveRowTo(1));
        assert_eq!(m.rows[1], ["3", "4"]);
        assert_eq!(focus, pos(1, 0));

        // Out-of-range MoveRowTo clamps to 1..=last.
        let (_, focus) = run_op(SAMPLE, pos(1, 0), TableOpKind::MoveRowTo(0));
        assert_eq!(focus, pos(1, 0));
        let (_, focus) = run_op(SAMPLE, pos(1, 0), TableOpKind::MoveRowTo(99));
        assert_eq!(focus, pos(2, 0));

        let (m, focus) = run_op(SAMPLE, pos(0, 0), TableOpKind::MoveColumnTo(1));
        assert_eq!(m.rows[0], ["b", "a"]);
        assert_eq!(focus, pos(0, 1));

        // Out-of-range MoveColumnTo clamps to last column.
        let (_, focus) = run_op(SAMPLE, pos(0, 0), TableOpKind::MoveColumnTo(99));
        assert_eq!(focus, pos(0, 1));
    }

    #[test]
    fn apply_op_edit_as_markdown() {
        let text = "before\n\n| a | b |\n|---|---|\n| 1 | 2 |\n";
        let analysis = analyze(text);
        let result = apply_op(&analysis, text, pos(1, 1), TableOpKind::EditAsMarkdown).unwrap();
        assert_eq!(
            result,
            TableOpResult::EditAsMarkdown {
                table: 0,
                caret: analysis.tables[0].range.start,
            }
        );
    }

    #[test]
    fn navigate_next_and_previous() {
        let analysis = analyze(SAMPLE);

        // Next within row.
        assert_eq!(
            navigate_cell(&analysis, SAMPLE, pos(0, 0), CellDirection::Next),
            Some((None, CellMove::Edit(pos(0, 1))))
        );
        // Next wraps to next row col 0.
        assert_eq!(
            navigate_cell(&analysis, SAMPLE, pos(0, 1), CellDirection::Next),
            Some((None, CellMove::Edit(pos(1, 0))))
        );
        // Next at last cell appends a new row.
        let (change, mv) =
            navigate_cell(&analysis, SAMPLE, pos(2, 1), CellDirection::Next).unwrap();
        assert_eq!(mv, CellMove::Edit(pos(3, 0)));
        let updated = apply_change(SAMPLE, &change.unwrap());
        let model = TableModel::from_analysis(&analyze(&updated), &updated, 0).unwrap();
        assert_eq!(model.rows.len(), 4);
        assert_eq!(model.rows[3], ["", ""]);

        // Previous within row.
        assert_eq!(
            navigate_cell(&analysis, SAMPLE, pos(1, 1), CellDirection::Previous),
            Some((None, CellMove::Edit(pos(1, 0))))
        );
        // Previous wraps to previous row last col.
        assert_eq!(
            navigate_cell(&analysis, SAMPLE, pos(1, 0), CellDirection::Previous),
            Some((None, CellMove::Edit(pos(0, 1))))
        );
        // Previous at (0, 0) does nothing.
        assert_eq!(
            navigate_cell(&analysis, SAMPLE, pos(0, 0), CellDirection::Previous),
            None
        );
    }

    #[test]
    fn navigate_below_appends_row_at_bottom() {
        let analysis = analyze(SAMPLE);

        assert_eq!(
            navigate_cell(&analysis, SAMPLE, pos(1, 1), CellDirection::Below),
            Some((None, CellMove::Edit(pos(2, 1))))
        );

        let (change, mv) =
            navigate_cell(&analysis, SAMPLE, pos(2, 1), CellDirection::Below).unwrap();
        assert_eq!(mv, CellMove::Edit(pos(3, 1)));
        let updated = apply_change(SAMPLE, &change.unwrap());
        let model = TableModel::from_analysis(&analyze(&updated), &updated, 0).unwrap();
        assert_eq!(model.rows.len(), 4);
        assert_eq!(model.rows[3], ["", ""]);
    }

    #[test]
    fn navigate_up_down_and_exit() {
        let text = "above\n| a | b |\n|---|---|\n| 1 | 2 |\n# after";
        let analysis = analyze(text);

        // Up within table.
        assert_eq!(
            navigate_cell(&analysis, text, pos(1, 1), CellDirection::Up),
            Some((None, CellMove::Edit(pos(0, 1))))
        );
        // Up from header leaves to end of line above table.
        assert_eq!(
            navigate_cell(&analysis, text, pos(0, 1), CellDirection::Up),
            Some((
                None,
                CellMove::Leave {
                    caret: "above".len()
                }
            ))
        );
        // Up from header at line 0 leaves to caret 0.
        let top_analysis = analyze(SAMPLE);
        assert_eq!(
            navigate_cell(&top_analysis, SAMPLE, pos(0, 0), CellDirection::Up),
            Some((None, CellMove::Leave { caret: 0 }))
        );

        // Down within table.
        assert_eq!(
            navigate_cell(&analysis, text, pos(0, 1), CellDirection::Down),
            Some((None, CellMove::Edit(pos(1, 1))))
        );
        // Down from last row leaves to start of line after table.
        let after_start = text.find("# after").unwrap();
        assert_eq!(
            navigate_cell(&analysis, text, pos(1, 1), CellDirection::Down),
            Some((None, CellMove::Leave { caret: after_start }))
        );
        // Down from last row at EOF leaves to text.len().
        let eof_text = "| a | b |\n|---|---|\n| 1 | 2 |";
        let eof_analysis = analyze(eof_text);
        assert_eq!(
            navigate_cell(&eof_analysis, eof_text, pos(1, 0), CellDirection::Down),
            Some((
                None,
                CellMove::Leave {
                    caret: eof_text.len()
                }
            ))
        );

        // Exit leaves to table range end.
        assert_eq!(
            navigate_cell(&analysis, text, pos(0, 0), CellDirection::Exit),
            Some((
                None,
                CellMove::Leave {
                    caret: analysis.tables[0].range.end
                }
            ))
        );

        // Invalid table index returns None.
        assert_eq!(
            navigate_cell(
                &analysis,
                text,
                CellPos {
                    table: 3,
                    row: 0,
                    column: 0
                },
                CellDirection::Next
            ),
            None
        );
    }
}
