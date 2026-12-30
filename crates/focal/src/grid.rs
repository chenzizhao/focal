//! Editing a table cell in place. The focused cell is a GPUI Kit `Input`; each
//! change rewrites the table's source through the buffer, and a whole cell
//! edit undoes as one step.

pub use focal_core::table_ops::TableOpKind;
use focal_core::table_ops::{
    CellDirection, CellMove, CellPos, TableOpResult, apply_op, navigate_cell, set_cell,
};
use focal_core::{EditKind, TableModel, editing::Change};
use gpui_kit::component::input::{InputEvent, InputState, Position};
use gpui_kit::{AppContext as _, Context, Entity, Subscription, Window};

use crate::editor::{CellBelow, CellDown, CellExit, CellNext, CellPrevious, CellUp, Editor};

/// A row or column operation on a table, from its menu or hover controls.
#[derive(Clone, Debug, PartialEq, gpui_kit::Action)]
#[action(namespace = focal, no_json)]
pub struct TableOp {
    pub table: usize,
    pub row: usize,
    pub column: usize,
    pub op: TableOpKind,
}

pub(crate) struct GridSession {
    pub table: usize,
    pub row: usize,
    pub column: usize,
    pub input: Entity<InputState>,
    pub session: u64,
    _subscription: Subscription,
}

impl Editor {
    /// Starts editing a cell, ending any other cell edit.
    pub(crate) fn edit_cell(
        &mut self,
        table: usize,
        row: usize,
        column: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The input reports changes as deferred events; write the cell being
        // left before its session is replaced, so no keystroke is lost.
        self.cell_changed(window, cx);
        let Some(model) = TableModel::from_analysis(&self.snapshot.analysis, self.text(), table)
        else {
            return;
        };
        if row >= model.rows.len() || column >= model.column_count() {
            return;
        }
        let value = model.cell(row, column).to_owned();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(value.clone()));
        // Clicking a cell puts the cursor at the end of its text.
        let end = u32::try_from(value.chars().count()).unwrap_or(u32::MAX);
        input.update(cx, |input, cx| {
            input.set_cursor_position(Position::new(0, end), window, cx);
        });
        let subscription =
            cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.cell_changed(window, cx);
                }
            });
        input.update(cx, |input, cx| input.focus(window, cx));
        self.next_grid_session += 1;
        self.reveal_cell.set(true);
        self.grid = Some(GridSession {
            table,
            row,
            column,
            input,
            session: self.next_grid_session,
            _subscription: subscription,
        });
        cx.notify();
    }

    fn cell_changed(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let Some(grid) = &self.grid else { return };
        let pos = CellPos {
            table: grid.table,
            row: grid.row,
            column: grid.column,
        };
        let session = grid.session;
        let value = grid.input.read(cx).value().to_string();
        let analysis = self.snapshot.analysis.clone();
        if let Some(change) = set_cell(&analysis, self.text(), pos, &value) {
            self.apply_in_grid(&change, EditKind::Grid(session), cx);
        }
    }

    /// Applies a table change while keeping the text caret on the same text.
    pub(crate) fn apply_in_grid(
        &mut self,
        change: &Change,
        kind: EditKind,
        cx: &mut Context<Self>,
    ) {
        let selection = self.shifted_selection(change);
        self.edit_keeping_grid(change.range.clone(), &change.text, selection, kind, cx);
    }

    /// Ends cell editing and puts the caret at `to` in the text.
    pub(crate) fn leave_grid(&mut self, to: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.close_cell(window, cx);
        self.move_to(to, cx);
    }

    /// Keeps what was typed in the open cell, if any, and returns focus to
    /// the text.
    pub(crate) fn close_cell(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.grid.is_some() {
            self.cell_changed(window, cx);
            self.grid = None;
            window.focus(&self.focus_handle, cx);
        }
    }

    fn navigate_grid(&mut self, dir: CellDirection, window: &mut Window, cx: &mut Context<Self>) {
        let Some(grid) = &self.grid else { return };
        let pos = CellPos {
            table: grid.table,
            row: grid.row,
            column: grid.column,
        };
        let analysis = self.snapshot.analysis.clone();
        let Some((change, mv)) = navigate_cell(&analysis, self.text(), pos, dir) else {
            return;
        };
        if let Some(change) = change {
            self.apply_in_grid(&change, EditKind::Other, cx);
        }
        match mv {
            CellMove::Edit(target) => {
                self.edit_cell(target.table, target.row, target.column, window, cx);
            }
            CellMove::Leave { caret } => self.leave_grid(caret, window, cx),
        }
    }

    pub(crate) fn cell_exit(&mut self, _: &CellExit, window: &mut Window, cx: &mut Context<Self>) {
        self.navigate_grid(CellDirection::Exit, window, cx);
    }
}

impl Editor {
    pub(crate) fn cell_next(&mut self, _: &CellNext, window: &mut Window, cx: &mut Context<Self>) {
        self.navigate_grid(CellDirection::Next, window, cx);
    }

    pub(crate) fn cell_previous(
        &mut self,
        _: &CellPrevious,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.navigate_grid(CellDirection::Previous, window, cx);
    }

    pub(crate) fn cell_below(
        &mut self,
        _: &CellBelow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.navigate_grid(CellDirection::Below, window, cx);
    }

    pub(crate) fn cell_up(&mut self, _: &CellUp, window: &mut Window, cx: &mut Context<Self>) {
        self.navigate_grid(CellDirection::Up, window, cx);
    }

    pub(crate) fn cell_down(&mut self, _: &CellDown, window: &mut Window, cx: &mut Context<Self>) {
        self.navigate_grid(CellDirection::Down, window, cx);
    }

    pub(crate) fn table_op(
        &mut self,
        action: &TableOp,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Close the cell first: its row and column may hold another cell once
        // the table changes shape.
        self.close_cell(window, cx);
        let pos = CellPos {
            table: action.table,
            row: action.row,
            column: action.column,
        };
        let analysis = self.snapshot.analysis.clone();
        let Some(result) = apply_op(&analysis, self.text(), pos, action.op) else {
            return;
        };
        match result {
            TableOpResult::EditAsMarkdown { table, caret } => {
                self.session.set_table_source(Some(table));
                window.focus(&self.focus_handle, cx);
                self.move_to(caret, cx);
            }
            TableOpResult::Updated { change, focus } => {
                if let Some(change) = change {
                    self.apply_in_grid(&change, EditKind::Other, cx);
                }
                self.edit_cell(focus.table, focus.row, focus.column, window, cx);
            }
        }
    }
}
