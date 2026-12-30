//! Headless editor session: owns the document buffer, encoding state,
//! selection, focus/fold/find state, and derived snapshot so any frontend
//! (macOS GPUI, iOS SwiftUI/UIKit, etc.) can delegate all Markdown editing
//! semantics synchronously in-process.

use std::collections::HashMap;
use std::ops::Range;

use crate::analysis::{Analysis, analyze};
use crate::blocks::DiagramLanguage;
use crate::buffer::{Buffer, EditKind};
use crate::codec::DocumentState;
use crate::display::{Caret, LineView, line_view};
use crate::editing::{self, Block, BlockPrefix, Change};
use crate::find;
use crate::focus::Focus;
use crate::rows::{FoldTitle, Row, build_rows, row_keys};
use crate::status::{StatusSummary, resolve_paste, status_summary};
use crate::table_ops::{
    CellDirection, CellMove, CellPos, TableOpKind, TableOpResult, apply_op, navigate_cell, set_cell,
};
use crate::text_stats::word_count;

/// What focus mode keeps bright around the caret.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FocusUnit {
    #[default]
    Paragraph,
    Sentence,
}

/// A high-level editing command issued by a frontend.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    InsertText(String),
    ReplaceRange {
        range: Range<usize>,
        text: String,
        selection: Range<usize>,
        kind: EditKind,
    },
    Backspace,
    Delete,
    DeleteWordBack,
    Newline,
    PlainNewline,
    Indent,
    Outdent,
    Undo,
    Redo,
    Bold,
    Italic,
    Highlight,
    Strikethrough,
    InlineCode,
    InsertLink,
    SetHeading(u8),
    ToggleBullets,
    ToggleNumbers,
    ToggleTask,
    ToggleQuote,
    InsertTable,
    InsertCodeBlock,
    InsertMath,
    ToggleFocusMode,
    Paste {
        plain: String,
        html: Option<String>,
        in_grid: bool,
    },
}

/// Summary of what a command changed, so frontends can update incrementally.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EditOutcome {
    pub text_changed: bool,
    pub edited_range: Option<Range<usize>>,
    pub inserted_len: usize,
    pub selection_changed: bool,
}

/// Derived view state rebuilt from the buffer and caret after each change.
#[derive(Clone, Debug, Default)]
pub struct SessionSnapshot {
    pub version: u64,
    pub analysis: Analysis,
    pub views: Vec<LineView>,
    pub rows: Vec<Row>,
    pub line_rows: Vec<usize>,
    pub folds: HashMap<usize, FoldTitle>,
    pub focus: Option<Focus>,
    pub keys: Vec<u64>,
}

/// Headless, UI-free editor session.
#[derive(Clone, Debug)]
pub struct EditorSession {
    buffer: Buffer,
    document: DocumentState,
    selection: Range<usize>,
    reversed: bool,
    marked: Option<Range<usize>>,
    focus_mode: bool,
    focus_unit: FocusUnit,
    fold_overrides: HashMap<String, bool>,
    table_source: Option<usize>,
    query: Option<String>,
    found: Vec<Range<usize>>,
    found_for: Option<(u64, String)>,
    cached_words: Option<(u64, usize)>,
    compute_rows: bool,
    snapshot: SessionSnapshot,
}

impl EditorSession {
    /// Creates a session from raw file bytes, preserving encoding and line endings.
    pub fn from_bytes(bytes: &[u8]) -> Self {
        let (document, text) = DocumentState::from_bytes(bytes);
        Self::from_text(text, document)
    }

    /// Creates an empty untitled session.
    pub fn untitled() -> Self {
        Self::from_text(String::new(), DocumentState::untitled())
    }

    /// Creates a session from decoded text and explicit document codec state.
    pub fn from_text(text: String, document: DocumentState) -> Self {
        let mut session = Self {
            buffer: Buffer::new(text),
            document,
            selection: 0..0,
            reversed: false,
            marked: None,
            focus_mode: false,
            focus_unit: FocusUnit::Paragraph,
            fold_overrides: HashMap::new(),
            table_source: None,
            query: None,
            found: Vec::new(),
            found_for: None,
            cached_words: None,
            compute_rows: false,
            snapshot: SessionSnapshot::default(),
        };
        session.refresh();
        session
    }

    /// Enables or disables building `views`, `rows`, `folds`, and `keys`
    /// during [`EditorSession::refresh`]. Lightweight frontends (e.g. iOS
    /// `UITextView`) leave this `false` to skip GPUI row layout on every edit.
    pub fn set_compute_rows(&mut self, enabled: bool) {
        if self.compute_rows != enabled {
            self.compute_rows = enabled;
            self.refresh();
        }
    }

    pub const fn buffer(&self) -> &Buffer {
        &self.buffer
    }

    pub const fn buffer_mut(&mut self) -> &mut Buffer {
        &mut self.buffer
    }

    /// Replaces the document text from an external reload (e.g. file changed on
    /// disk), resetting the buffer and clamping the selection.
    pub fn replace_document(&mut self, text: String, document: DocumentState) {
        self.buffer = Buffer::new(text);
        self.document = document;
        let len = self.buffer.text().len();
        self.selection = self.selection.start.min(len)..self.selection.end.min(len);
        self.reversed = false;
        self.marked = None;
        self.cached_words = None;
        self.found_for = None;
        self.refresh();
    }

    /// Replaces the entire text as a single undoable step (e.g. external reload
    /// on disk), updating encoding format and selection, marking saved, and
    /// refreshing derived state.
    pub fn reload_text(
        &mut self,
        text: &str,
        format: crate::encoding::Format,
        selection: Range<usize>,
    ) {
        self.document.format = format;
        self.buffer.replace_all(text, selection.clone());
        let len = self.buffer.text().len();
        self.selection = clamp_char_boundary(self.text(), selection.start.min(len))
            ..clamp_char_boundary(self.text(), selection.end.min(len));
        self.reversed = false;
        self.marked = None;
        self.document.mark_saved(self.buffer.version());
        self.refresh();
    }

    pub fn set_fold_overrides(&mut self, overrides: HashMap<String, bool>) {
        self.fold_overrides = overrides;
        if self.compute_rows {
            self.refresh();
        }
    }

    pub fn text(&self) -> &str {
        self.buffer.text()
    }

    pub const fn version(&self) -> u64 {
        self.buffer.version()
    }

    pub const fn is_dirty(&self) -> bool {
        self.document.is_dirty(self.buffer.version())
    }

    pub const fn document(&self) -> &DocumentState {
        &self.document
    }

    pub const fn document_mut(&mut self) -> &mut DocumentState {
        &mut self.document
    }

    pub fn selection(&self) -> Range<usize> {
        self.selection.clone()
    }

    pub const fn reversed(&self) -> bool {
        self.reversed
    }

    /// The moving end of the selection (the caret).
    pub const fn head(&self) -> usize {
        if self.reversed {
            self.selection.start
        } else {
            self.selection.end
        }
    }

    /// The fixed (anchor) end of the selection.
    pub const fn tail(&self) -> usize {
        if self.reversed {
            self.selection.end
        } else {
            self.selection.start
        }
    }

    pub fn marked(&self) -> Option<Range<usize>> {
        self.marked.clone()
    }

    pub const fn focus_mode(&self) -> bool {
        self.focus_mode
    }

    pub const fn focus_unit(&self) -> FocusUnit {
        self.focus_unit
    }

    pub const fn table_source(&self) -> Option<usize> {
        self.table_source
    }

    pub const fn fold_overrides(&self) -> &HashMap<String, bool> {
        &self.fold_overrides
    }

    pub const fn snapshot(&self) -> &SessionSnapshot {
        &self.snapshot
    }

    pub fn query(&self) -> Option<&str> {
        self.query.as_deref()
    }

    pub fn found(&self) -> &[Range<usize>] {
        &self.found
    }

    /// Clamps and updates the selection, refreshing derived views if changed.
    pub fn set_selection(&mut self, range: Range<usize>, reversed: bool) -> bool {
        let len = self.text().len();
        let clamped = clamp_char_boundary(self.text(), range.start.min(len))
            ..clamp_char_boundary(self.text(), range.end.min(len));
        let clamped = if clamped.start <= clamped.end {
            clamped
        } else {
            clamped.end..clamped.start
        };
        let reversed = reversed && !clamped.is_empty();
        let changed = self.selection != clamped || self.reversed != reversed;
        self.selection = clamped;
        self.reversed = reversed;
        if changed {
            self.refresh();
        }
        changed
    }

    pub fn set_marked(&mut self, marked: Option<Range<usize>>) {
        self.marked = marked;
    }

    pub fn set_focus_mode(&mut self, enabled: bool) {
        if self.focus_mode != enabled {
            self.focus_mode = enabled;
            self.refresh();
        }
    }

    pub fn set_focus_unit(&mut self, unit: FocusUnit) {
        if self.focus_unit != unit {
            self.focus_unit = unit;
            if self.focus_mode {
                self.refresh();
            }
        }
    }

    pub fn set_fold_override(&mut self, key: String, folded: bool) {
        self.fold_overrides.insert(key, folded);
        self.refresh();
    }

    pub fn set_table_source(&mut self, table: Option<usize>) {
        if self.table_source != table {
            self.table_source = table;
            self.refresh();
        }
    }

    /// Encodes the current text back to bytes using the document's format.
    pub fn encode_for_save(&mut self) -> Vec<u8> {
        let text = self.buffer.text().to_owned();
        self.document.encode_for_save(&text)
    }

    /// Marks the current buffer version as saved.
    pub const fn mark_saved(&mut self) {
        self.document.mark_saved(self.buffer.version());
    }

    /// Computes the status bar summary (heading, word count, active styles).
    pub fn status(&mut self) -> StatusSummary {
        let version = self.buffer.version();
        let words = match self.cached_words {
            Some((cached, words)) if cached == version => words,
            _ => {
                let words = word_count(self.text());
                self.cached_words = Some((version, words));
                words
            }
        };
        status_summary(
            &self.snapshot.analysis,
            self.text(),
            self.selection.clone(),
            self.head(),
            self.focus_mode,
            self.document.storage_note(),
            Some(words),
        )
    }

    /// Rebuilds the derived snapshot using default diagram capability (`true`).
    pub fn refresh(&mut self) {
        self.refresh_with(|_| true);
    }

    /// Rebuilds the derived snapshot using a frontend-supplied diagram predicate.
    pub fn refresh_with(&mut self, can_draw_diagram: impl Fn(DiagramLanguage) -> bool) {
        let version = self.buffer.version();
        let reuse_analysis =
            self.snapshot.version == version && self.snapshot.analysis.line_count() > 0;
        let analysis = if reuse_analysis {
            std::mem::take(&mut self.snapshot.analysis)
        } else {
            analyze(self.buffer.text())
        };
        let text = self.buffer.text();
        let head = self.head();
        let focus = self.focus_mode.then(|| {
            Focus::at(
                &analysis,
                text,
                head,
                self.focus_unit == FocusUnit::Sentence,
            )
        });
        let (views, rows, line_rows, folds, keys) = if self.compute_rows {
            let caret = Caret::new(&analysis, self.selection.clone(), head);
            let views: Vec<LineView> = (0..analysis.line_count())
                .map(|line| line_view(&analysis, text, line, Some(&caret)))
                .collect();
            let layout = build_rows(
                &analysis,
                text,
                head,
                &self.fold_overrides,
                self.table_source,
                can_draw_diagram,
            );
            let keys = row_keys(
                &layout.rows,
                &analysis,
                text,
                &views,
                focus.as_ref(),
                &layout.folds,
            );
            (views, layout.rows, layout.line_rows, layout.folds, keys)
        } else {
            (
                Vec::new(),
                Vec::new(),
                Vec::new(),
                HashMap::new(),
                Vec::new(),
            )
        };
        self.refresh_find_matches(version);
        self.snapshot = SessionSnapshot {
            version,
            analysis,
            views,
            rows,
            line_rows,
            folds,
            focus,
            keys,
        };
    }

    /// Applies a high-level editing command and refreshes the snapshot.
    pub fn apply(&mut self, command: Command) -> EditOutcome {
        match command {
            Command::InsertText(text) => self.insert_text(&text, EditKind::Typing),
            Command::ReplaceRange {
                range,
                text,
                selection,
                kind,
            } => self.edit(range, &text, selection, kind),
            Command::Backspace => self.backspace(),
            Command::Delete => self.delete(),
            Command::DeleteWordBack => self.delete_word_back(),
            Command::Newline => self.newline(),
            Command::PlainNewline => {
                let ending = self.buffer.line_ending();
                self.insert_text(ending, EditKind::Other)
            }
            Command::Indent => self.indent(),
            Command::Outdent => self.outdent(),
            Command::Undo => self.undo(),
            Command::Redo => self.redo(),
            Command::Bold => self.toggle_wrap("**"),
            Command::Italic => self.toggle_wrap("_"),
            Command::Highlight => self.toggle_wrap("=="),
            Command::Strikethrough => self.toggle_wrap("~~"),
            Command::InlineCode => self.toggle_wrap("`"),
            Command::InsertLink => {
                let change = editing::insert_link(self.text(), &self.selection);
                self.apply_change(change)
            }
            Command::SetHeading(level) => {
                let change = editing::set_heading(
                    self.text(),
                    &self.snapshot.analysis.lines,
                    &self.selection,
                    level,
                );
                self.apply_change(change)
            }
            Command::ToggleBullets => self.toggle_prefix(BlockPrefix::Bullet),
            Command::ToggleNumbers => self.toggle_prefix(BlockPrefix::Numbered),
            Command::ToggleTask => self.toggle_prefix(BlockPrefix::Task),
            Command::ToggleQuote => self.toggle_prefix(BlockPrefix::Quote),
            Command::InsertTable => self.insert_block(Block::Table),
            Command::InsertCodeBlock => self.insert_block(Block::CodeBlock),
            Command::InsertMath => self.insert_block(Block::Math),
            Command::ToggleFocusMode => {
                self.focus_mode = !self.focus_mode;
                self.refresh();
                EditOutcome::default()
            }
            Command::Paste {
                plain,
                html,
                in_grid,
            } => {
                let head = self.head();
                let line = self.snapshot.analysis.lines.line_of(head);
                let resolved = if let Some(view) = self.snapshot.views.get(line) {
                    resolve_paste(
                        &self.snapshot.analysis,
                        view,
                        self.text(),
                        self.selection.clone(),
                        head,
                        in_grid,
                        &plain,
                        html.as_deref(),
                    )
                } else {
                    let caret = Caret::new(&self.snapshot.analysis, self.selection.clone(), head);
                    let view = line_view(&self.snapshot.analysis, self.text(), line, Some(&caret));
                    resolve_paste(
                        &self.snapshot.analysis,
                        &view,
                        self.text(),
                        self.selection.clone(),
                        head,
                        in_grid,
                        &plain,
                        html.as_deref(),
                    )
                };
                self.insert_text(&resolved, EditKind::Other)
            }
        }
    }

    /// Applies an [`editing::Change`] with `EditKind::Other`.
    pub fn apply_change(&mut self, change: Change) -> EditOutcome {
        self.edit(
            change.range,
            &change.text,
            change.selection,
            EditKind::Other,
        )
    }

    /// Applies a change while shifting the current selection to follow the text.
    pub fn apply_change_keeping_selection(
        &mut self,
        change: &Change,
        kind: EditKind,
    ) -> EditOutcome {
        let selection = self.shifted_selection(change);
        self.edit(change.range.clone(), &change.text, selection, kind)
    }

    /// Computes where the current selection lands after `change`.
    pub fn shifted_selection(&self, change: &Change) -> Range<usize> {
        let range = &change.range;
        let shift = |at: usize| {
            if at >= range.end {
                at - range.len() + change.text.len()
            } else if at > range.start {
                range.start + change.text.len()
            } else {
                at
            }
        };
        shift(self.selection.start)..shift(self.selection.end)
    }

    /// Updates a table cell value, coalescing edits within `grid_session`.
    pub fn set_table_cell(&mut self, pos: CellPos, value: &str, grid_session: u64) -> EditOutcome {
        let Some(change) = set_cell(&self.snapshot.analysis, self.text(), pos, value) else {
            return EditOutcome::default();
        };
        self.apply_change_keeping_selection(&change, EditKind::Grid(grid_session))
    }

    /// Applies a structural table operation (row/column insert, delete, align, move).
    pub fn apply_table_op(
        &mut self,
        pos: CellPos,
        op: TableOpKind,
    ) -> Option<(EditOutcome, TableOpResult)> {
        let result = apply_op(&self.snapshot.analysis, self.text(), pos, op)?;
        let outcome = match &result {
            TableOpResult::EditAsMarkdown { table, caret } => {
                self.table_source = Some(*table);
                let changed = self.set_selection(*caret..*caret, false);
                EditOutcome {
                    selection_changed: changed,
                    ..EditOutcome::default()
                }
            }
            TableOpResult::Updated {
                change: Some(change),
                ..
            } => self.apply_change_keeping_selection(change, EditKind::Other),
            TableOpResult::Updated { change: None, .. } => EditOutcome::default(),
        };
        Some((outcome, result))
    }

    /// Navigates between table cells, auto-appending a row on `Next`/`Below` at the end.
    pub fn navigate_table_cell(
        &mut self,
        pos: CellPos,
        dir: CellDirection,
    ) -> Option<(EditOutcome, CellMove)> {
        let (change, cell_move) = navigate_cell(&self.snapshot.analysis, self.text(), pos, dir)?;
        let mut outcome = match change {
            Some(change) => self.apply_change_keeping_selection(&change, EditKind::Other),
            None => EditOutcome::default(),
        };
        if let CellMove::Leave { caret } = cell_move {
            outcome.selection_changed |= self.set_selection(caret..caret, false);
        }
        Some((outcome, cell_move))
    }

    // ---- Find & Replace --------------------------------------------------

    pub fn set_query(&mut self, query: Option<String>) {
        self.query = query.filter(|q| !q.is_empty());
        self.refresh_find_matches(self.buffer.version());
    }

    pub fn find_step(&mut self, forward: bool) -> Option<Range<usize>> {
        self.refresh_find_matches(self.buffer.version());
        let ix = if forward {
            find::next_match(&self.found, self.selection.end)
        } else {
            find::previous_match(&self.found, self.selection.start)
        }?;
        let target = self.found[ix].clone();
        self.set_selection(target.clone(), false);
        Some(target)
    }

    pub fn replace_current(&mut self, replacement: &str) -> bool {
        self.refresh_find_matches(self.buffer.version());
        if !self.found.contains(&self.selection) {
            return false;
        }
        let range = self.selection.clone();
        let end = range.start + replacement.len();
        self.edit(range, replacement, end..end, EditKind::Other);
        let _ = self.find_step(true);
        true
    }

    pub fn replace_all(&mut self, replacement: &str) -> bool {
        self.refresh_find_matches(self.buffer.version());
        let Some(change) = find::replace_all(&self.found, self.text(), replacement) else {
            return false;
        };
        self.apply_change(change);
        true
    }

    pub fn find_status(&self) -> Option<(Option<usize>, usize)> {
        self.query.as_ref()?;
        let current = self.found.iter().position(|m| *m == self.selection);
        Some((current, self.found.len()))
    }

    // ---- Internal helpers ------------------------------------------------

    fn refresh_find_matches(&mut self, version: u64) {
        let Some(query) = self.query.as_ref().filter(|q| !q.is_empty()) else {
            self.found.clear();
            self.found_for = None;
            return;
        };
        if self.found_for.as_ref() == Some(&(version, query.clone())) {
            return;
        }
        self.found = find::find_all(self.text(), query);
        self.found_for = Some((version, query.clone()));
    }

    fn edit(
        &mut self,
        range: Range<usize>,
        new: &str,
        selection: Range<usize>,
        kind: EditKind,
    ) -> EditOutcome {
        let before = self.selection.clone();
        let edited_range = range.clone();
        let inserted_len = new.len();
        self.buffer
            .edit(range, new, before.clone(), selection.clone(), kind);
        self.selection = selection;
        self.reversed = false;
        self.refresh();
        EditOutcome {
            text_changed: true,
            edited_range: Some(edited_range),
            inserted_len,
            selection_changed: self.selection != before,
        }
    }

    fn insert_text(&mut self, text: &str, kind: EditKind) -> EditOutcome {
        let range = self.marked.take().unwrap_or_else(|| self.selection.clone());
        let caret = range.start + text.len();
        self.edit(range, text, caret..caret, kind)
    }

    fn backspace(&mut self) -> EditOutcome {
        if self.selection.is_empty() {
            let head = self.head();
            if let Some(change) = editing::backspace_prefix(&self.snapshot.analysis, head) {
                return self.apply_change(change);
            }
            let start = self.buffer.previous_grapheme(head);
            if start == head {
                return EditOutcome::default();
            }
            self.edit(start..head, "", start..start, EditKind::Deleting)
        } else {
            let start = self.selection.start;
            self.edit(self.selection.clone(), "", start..start, EditKind::Other)
        }
    }

    fn delete(&mut self) -> EditOutcome {
        if self.selection.is_empty() {
            let head = self.head();
            let end = self.buffer.next_grapheme(head);
            if end == head {
                return EditOutcome::default();
            }
            self.edit(head..end, "", head..head, EditKind::Other)
        } else {
            let start = self.selection.start;
            self.edit(self.selection.clone(), "", start..start, EditKind::Other)
        }
    }

    fn delete_word_back(&mut self) -> EditOutcome {
        let head = self.head();
        let start = if self.selection.is_empty() {
            self.buffer.previous_word(head)
        } else {
            self.selection.start
        };
        let end = self.selection.end.max(head);
        if start == end {
            return EditOutcome::default();
        }
        self.edit(start..end, "", start..start, EditKind::Other)
    }

    fn newline(&mut self) -> EditOutcome {
        let lines = &self.snapshot.analysis.lines;
        let line = lines.range(lines.line_of(self.selection.start));
        let ending = self.buffer.line_ending();
        match editing::continue_list(self.text(), &line, &self.selection, ending) {
            Some(change) => self.apply_change(change),
            None => self.insert_text(ending, EditKind::Other),
        }
    }

    fn indent(&mut self) -> EditOutcome {
        let lines = &self.snapshot.analysis.lines;
        let line = lines.line_of(self.head());
        match editing::indent_list_item(self.text(), lines, line) {
            Some(change) => self.apply_change_keeping_selection(&change, EditKind::Other),
            None => self.insert_text("\t", EditKind::Typing),
        }
    }

    fn outdent(&mut self) -> EditOutcome {
        let lines = &self.snapshot.analysis.lines;
        let line = lines.line_of(self.head());
        match editing::outdent_list_item(self.text(), lines, line) {
            Some(change) => self.apply_change_keeping_selection(&change, EditKind::Other),
            None => EditOutcome::default(),
        }
    }

    fn undo(&mut self) -> EditOutcome {
        let Some(selection) = self.buffer.undo() else {
            return EditOutcome::default();
        };
        self.restore(selection)
    }

    fn redo(&mut self) -> EditOutcome {
        let Some(selection) = self.buffer.redo() else {
            return EditOutcome::default();
        };
        self.restore(selection)
    }

    fn restore(&mut self, selection: Range<usize>) -> EditOutcome {
        let before = self.selection.clone();
        let len = self.text().len();
        self.selection = selection.start.min(len)..selection.end.min(len);
        self.reversed = false;
        self.refresh();
        EditOutcome {
            text_changed: true,
            edited_range: None,
            inserted_len: 0,
            selection_changed: self.selection != before,
        }
    }

    fn toggle_wrap(&mut self, marker: &str) -> EditOutcome {
        let change = editing::toggle_wrap(self.text(), &self.selection, marker);
        self.apply_change(change)
    }

    fn toggle_prefix(&mut self, prefix: BlockPrefix) -> EditOutcome {
        let change = editing::toggle_prefix(
            self.text(),
            &self.snapshot.analysis.lines,
            &self.selection,
            prefix,
        );
        self.apply_change(change)
    }

    fn insert_block(&mut self, block: Block) -> EditOutcome {
        let change = editing::insert_block(
            self.text(),
            &self.snapshot.analysis.lines,
            &self.selection,
            block,
        );
        self.apply_change(change)
    }
}

fn clamp_char_boundary(text: &str, mut index: usize) -> usize {
    index = index.min(text.len());
    while index > 0 && !text.is_char_boundary(index) {
        index -= 1;
    }
    index
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::InlineStyle;
    use crate::status::ActiveList;

    #[test]
    fn round_trips_bytes_and_tracks_dirty_state() {
        let raw = b"# Title\r\n\r\nHello world\r\n";
        let mut session = EditorSession::from_bytes(raw);
        assert!(!session.is_dirty());
        assert_eq!(session.encode_for_save(), raw);

        session.set_selection(11..16, false);
        let outcome = session.apply(Command::Bold);
        assert!(outcome.text_changed);
        assert!(session.is_dirty());
        assert_eq!(session.text(), "# Title\r\n\r\n**Hello** world\r\n");

        session.apply(Command::Undo);
        assert_eq!(session.text(), "# Title\r\n\r\nHello world\r\n");
        assert_eq!(session.encode_for_save(), raw);
        session.mark_saved();
        assert!(!session.is_dirty());
    }

    #[test]
    fn formatting_lists_and_status_summary_stay_in_sync() {
        let mut session = EditorSession::untitled();
        session.apply(Command::InsertText("hello world".to_owned()));
        session.set_selection(0..5, false);
        session.apply(Command::Bold);
        session.apply(Command::ToggleBullets);
        assert_eq!(session.text(), "- **hello** world");

        session.set_selection(5..5, false);
        let status = session.status();
        assert_eq!(status.words, 2);
        assert_eq!(status.active.list, Some(ActiveList::Bullets));
        assert!(status.active.styles.contains(InlineStyle::STRONG));
    }

    #[test]
    fn paste_links_url_over_selection_and_converts_html() {
        let mut session = EditorSession::from_bytes(b"click here");
        session.set_selection(6..10, false);
        session.apply(Command::Paste {
            plain: "https://example.com".to_owned(),
            html: None,
            in_grid: false,
        });
        assert_eq!(session.text(), "click [here](https://example.com)");
    }

    #[test]
    fn find_and_replace_updates_matches_and_selection() {
        let mut session = EditorSession::from_bytes(b"one two one");
        session.set_query(Some("one".to_owned()));
        assert_eq!(session.found(), &[0..3, 8..11]);
        assert_eq!(session.find_step(true), Some(0..3));
        assert_eq!(session.find_status(), Some((Some(0), 2)));

        assert!(session.replace_current("ONE"));
        assert_eq!(session.text(), "ONE two one");
        assert!(session.replace_all("1"));
        assert_eq!(session.text(), "1 two 1");
    }

    #[test]
    fn table_cell_edits_and_navigation_work_through_session() {
        let mut session = EditorSession::from_bytes(b"| A | B |\n| - | - |\n| 1 | 2 |\n");
        let outcome = session.set_table_cell(
            CellPos {
                table: 0,
                row: 1,
                column: 0,
            },
            "10",
            1,
        );
        assert!(outcome.text_changed);
        let model =
            crate::TableModel::from_analysis(&session.snapshot().analysis, session.text(), 0)
                .expect("table should remain valid");
        assert_eq!(model.cell(1, 0), "10");
        assert_eq!(model.cell(1, 1), "2");

        let (_, moved) = session
            .navigate_table_cell(
                CellPos {
                    table: 0,
                    row: 1,
                    column: 1,
                },
                CellDirection::Next,
            )
            .expect("table navigation should succeed");
        assert_eq!(
            moved,
            CellMove::Edit(CellPos {
                table: 0,
                row: 2,
                column: 0,
            })
        );
    }

    #[test]
    fn focus_mode_populates_snapshot_focus_and_updates_status() {
        let mut session = EditorSession::from_bytes(b"First paragraph.\n\nSecond paragraph.");
        assert!(session.snapshot().focus.is_none());
        session.apply(Command::ToggleFocusMode);
        assert!(session.focus_mode());
        assert!(session.snapshot().focus.is_some());
        assert!(session.status().active.focus);
    }
}
