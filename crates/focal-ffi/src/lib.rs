//! `UniFFI` bridge exposing [`focal_core::EditorSession`] to Swift and other
//! foreign frontends.

// UniFFI's `setup_scaffolding!()` and `#[uniffi::export]` proc macros expand
// to `unsafe` FFI glue internally. All hand-written code in this crate is safe.
#![allow(unsafe_code)]

use std::ops::Range;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use focal_core::analysis::{InlineStyle, LineKind};
use focal_core::buffer::EditKind;
use focal_core::focus;
use focal_core::session::{Command, EditorSession};

uniffi::setup_scaffolding!();

// InlineStyle bitmask constants matching `focal_core::analysis::InlineStyle`.
pub const STYLE_NONE: u32 = 0;
pub const STYLE_STRONG: u32 = 1;
pub const STYLE_EMPHASIS: u32 = 1 << 1;
pub const STYLE_STRIKETHROUGH: u32 = 1 << 2;
pub const STYLE_CODE: u32 = 1 << 3;
pub const STYLE_LINK: u32 = 1 << 4;
pub const STYLE_HIGHLIGHT: u32 = 1 << 5;
pub const STYLE_MATH: u32 = 1 << 6;
pub const STYLE_MARKER: u32 = 1 << 7;
pub const STYLE_HTML: u32 = 1 << 8;
pub const STYLE_FOOTNOTE: u32 = 1 << 9;
pub const STYLE_IMAGE: u32 = 1 << 10;
pub const STYLE_TASK_DONE: u32 = 1 << 13;
pub const STYLE_ALERT_TITLE: u32 = 1 << 14;
pub const STYLE_LABEL: u32 = 1 << 15;
pub const STYLE_MISSPELLED: u32 = 1 << 16;
pub const STYLE_TAG: u32 = 1 << 17;
pub const STYLE_GRAMMAR: u32 = 1 << 18;
pub const STYLE_STYLE: u32 = 1 << 19;
pub const STYLE_ADJECTIVE: u32 = 1 << 20;
pub const STYLE_NOUN: u32 = 1 << 21;
pub const STYLE_ADVERB: u32 = 1 << 22;
pub const STYLE_VERB: u32 = 1 << 23;
pub const STYLE_CONJUNCTION: u32 = 1 << 24;
pub const STYLE_NOTED: u32 = 1 << 25;

/// A UTF-8 byte range in the document buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Record)]
pub struct FfiRange {
    pub start: u64,
    pub end: u64,
}

/// One styled run within a displayed line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Record)]
pub struct FfiStyleRun {
    pub len: u64,
    pub style_bits: u32,
}

/// One line as displayed by the frontend, with markers hidden or revealed
/// according to the current caret/selection.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct FfiLineView {
    pub line: u64,
    pub text: String,
    pub runs: Vec<FfiStyleRun>,
    pub heading_level: u8,
    pub dimmed: bool,
}

/// One raw source line with exact byte offsets and style runs (keeping all
/// Markdown markers in place tagged with `STYLE_MARKER`), for native text views
/// (`UITextView` / `NSTextView`) that edit the source buffer directly.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct FfiSourceLine {
    pub line: u64,
    pub start: u64,
    pub content_start: u64,
    pub end: u64,
    pub runs: Vec<FfiStyleRun>,
    pub heading_level: u8,
    pub dimmed: bool,
    pub caret_on_line: bool,
}

/// Status bar summary for the document and current caret.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
#[allow(clippy::struct_excessive_bools)]
pub struct FfiStatus {
    pub storage: Option<String>,
    pub heading: u8,
    pub words: u64,
    pub selected_words: u64,
    pub minutes: u64,
    pub is_bold: bool,
    pub is_italic: bool,
    pub is_code: bool,
    pub is_quote: bool,
    pub focus_mode: bool,
    pub is_dirty: bool,
}

/// Summary of what applying a command changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Record)]
pub struct FfiEditOutcome {
    pub text_changed: bool,
    pub selection_changed: bool,
    pub selection: FfiRange,
    pub version: u64,
    pub is_dirty: bool,
}

/// High-level editing commands exposed over FFI.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum FfiCommand {
    InsertText {
        text: String,
    },
    ReplaceRange {
        start: u64,
        end: u64,
        text: String,
        selection_start: u64,
        selection_end: u64,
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
    SetHeading {
        level: u8,
    },
    ToggleBullets,
    ToggleNumbers,
    ToggleTask,
    ToggleQuote,
    ToggleFocusMode,
    Paste {
        plain: String,
        html: Option<String>,
    },
}

/// Thread-safe handle to a headless [`EditorSession`].
#[derive(Debug, uniffi::Object)]
pub struct FocalSession {
    inner: Mutex<EditorSession>,
}

impl FocalSession {
    fn lock(&self) -> MutexGuard<'_, EditorSession> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[uniffi::export]
impl FocalSession {
    /// Creates an empty untitled editing session.
    #[uniffi::constructor]
    pub fn new_untitled() -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(EditorSession::untitled()),
        })
    }

    /// Creates an editing session from raw file bytes, preserving encoding and
    /// line endings for byte-identical round-tripping.
    #[uniffi::constructor]
    #[allow(clippy::needless_pass_by_value)]
    pub fn from_bytes(bytes: Vec<u8>) -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(EditorSession::from_bytes(&bytes)),
        })
    }

    /// Returns the full UTF-8 document text.
    pub fn text(&self) -> String {
        self.lock().text().to_owned()
    }

    /// Returns the current selection as a UTF-8 byte range.
    pub fn selection(&self) -> FfiRange {
        to_ffi_range(&self.lock().selection())
    }

    /// Updates the selection (clamped to valid UTF-8 character boundaries).
    /// Returns `true` if the selection or direction changed.
    pub fn set_selection(&self, start: u64, end: u64, reversed: bool) -> bool {
        self.lock()
            .set_selection(to_usize(start)..to_usize(end), reversed)
    }

    /// Applies an editing command and returns the resulting outcome.
    pub fn apply(&self, command: FfiCommand) -> FfiEditOutcome {
        let mut session = self.lock();
        let cmd = match command {
            FfiCommand::InsertText { text } => Command::InsertText(text),
            FfiCommand::ReplaceRange {
                start,
                end,
                text,
                selection_start,
                selection_end,
            } => {
                let range = clamp_range(session.text(), start, end);
                let new_len = session.text().len() - range.len() + text.len();
                let sel_start = to_usize(selection_start).min(new_len);
                let sel_end = to_usize(selection_end).min(new_len);
                let selection = if sel_start <= sel_end {
                    sel_start..sel_end
                } else {
                    sel_end..sel_start
                };
                Command::ReplaceRange {
                    range,
                    text,
                    selection,
                    kind: EditKind::Other,
                }
            }
            FfiCommand::Backspace => Command::Backspace,
            FfiCommand::Delete => Command::Delete,
            FfiCommand::DeleteWordBack => Command::DeleteWordBack,
            FfiCommand::Newline => Command::Newline,
            FfiCommand::PlainNewline => Command::PlainNewline,
            FfiCommand::Indent => Command::Indent,
            FfiCommand::Outdent => Command::Outdent,
            FfiCommand::Undo => Command::Undo,
            FfiCommand::Redo => Command::Redo,
            FfiCommand::Bold => Command::Bold,
            FfiCommand::Italic => Command::Italic,
            FfiCommand::Highlight => Command::Highlight,
            FfiCommand::Strikethrough => Command::Strikethrough,
            FfiCommand::InlineCode => Command::InlineCode,
            FfiCommand::InsertLink => Command::InsertLink,
            FfiCommand::SetHeading { level } => Command::SetHeading(level),
            FfiCommand::ToggleBullets => Command::ToggleBullets,
            FfiCommand::ToggleNumbers => Command::ToggleNumbers,
            FfiCommand::ToggleTask => Command::ToggleTask,
            FfiCommand::ToggleQuote => Command::ToggleQuote,
            FfiCommand::ToggleFocusMode => Command::ToggleFocusMode,
            FfiCommand::Paste { plain, html } => Command::Paste {
                plain,
                html,
                in_grid: false,
            },
        };
        let outcome = session.apply(cmd);
        FfiEditOutcome {
            text_changed: outcome.text_changed,
            selection_changed: outcome.selection_changed,
            selection: to_ffi_range(&session.selection()),
            version: session.version(),
            is_dirty: session.is_dirty(),
        }
    }

    /// Returns the displayed view for every line in the document.
    pub fn line_views(&self) -> Vec<FfiLineView> {
        let session = self.lock();
        let snapshot = session.snapshot();
        snapshot
            .views
            .iter()
            .enumerate()
            .map(|(line, view)| {
                let heading_level = match snapshot.analysis.info(line).kind {
                    LineKind::Heading(level) => level,
                    _ => 0,
                };
                let dimmed = focus::dims(
                    snapshot.focus.as_ref(),
                    &snapshot.analysis,
                    &(line..line + 1),
                );
                let runs = view
                    .runs
                    .iter()
                    .map(|run| FfiStyleRun {
                        len: to_u64(run.len),
                        style_bits: encode_style_bits(run.style),
                    })
                    .collect();
                FfiLineView {
                    line: to_u64(line),
                    text: view.text.clone(),
                    runs,
                    heading_level,
                    dimmed,
                }
            })
            .collect()
    }

    /// Returns source-aligned style runs for every line in the raw document,
    /// keeping all Markdown markers in place (tagged with `STYLE_MARKER`) so
    /// native `UITextView` / `NSTextView` buffers stay 1:1 with source offsets.
    pub fn source_lines(&self) -> Vec<FfiSourceLine> {
        let session = self.lock();
        let snapshot = session.snapshot();
        let text = session.text();
        let head_line = snapshot.analysis.lines.line_of(session.head());
        (0..snapshot.analysis.line_count())
            .map(|line| {
                let raw = snapshot.analysis.lines.range(line);
                let content = snapshot.analysis.content_range(line);
                let caret = focal_core::Caret::new(&snapshot.analysis, raw.clone(), raw.start);
                let view = focal_core::line_view(&snapshot.analysis, text, line, Some(&caret));
                let heading_level = match snapshot.analysis.info(line).kind {
                    LineKind::Heading(level) => level,
                    _ => 0,
                };
                let dimmed = focus::dims(
                    snapshot.focus.as_ref(),
                    &snapshot.analysis,
                    &(line..line + 1),
                );
                let runs = view
                    .runs
                    .iter()
                    .map(|run| FfiStyleRun {
                        len: to_u64(run.len),
                        style_bits: encode_style_bits(run.style),
                    })
                    .collect();
                FfiSourceLine {
                    line: to_u64(line),
                    start: to_u64(raw.start),
                    content_start: to_u64(content.start),
                    end: to_u64(raw.end),
                    runs,
                    heading_level,
                    dimmed,
                    caret_on_line: line == head_line,
                }
            })
            .collect()
    }

    /// Computes the status bar summary for the document and caret.
    pub fn status(&self) -> FfiStatus {
        let mut session = self.lock();
        let is_dirty = session.is_dirty();
        let summary = session.status();
        FfiStatus {
            storage: summary.storage,
            heading: summary.heading,
            words: to_u64(summary.words),
            selected_words: to_u64(summary.selected_words),
            minutes: to_u64(summary.minutes),
            is_bold: summary.active.styles.contains(InlineStyle::STRONG),
            is_italic: summary.active.styles.contains(InlineStyle::EMPHASIS),
            is_code: summary.active.styles.contains(InlineStyle::CODE),
            is_quote: summary.active.quote,
            focus_mode: summary.active.focus,
            is_dirty,
        }
    }

    /// Encodes the document back to bytes using its original encoding and line
    /// endings.
    pub fn encode_for_save(&self) -> Vec<u8> {
        self.lock().encode_for_save()
    }

    /// Marks the current buffer version as saved.
    pub fn mark_saved(&self) {
        self.lock().mark_saved();
    }
}

fn to_u64(value: usize) -> u64 {
    u64::try_from(value).unwrap_or(u64::MAX)
}

fn to_usize(value: u64) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

fn to_ffi_range(range: &Range<usize>) -> FfiRange {
    FfiRange {
        start: to_u64(range.start),
        end: to_u64(range.end),
    }
}

fn clamp_char_boundary(text: &str, index: usize) -> usize {
    let mut clamped = index.min(text.len());
    while clamped > 0 && !text.is_char_boundary(clamped) {
        clamped -= 1;
    }
    clamped
}

fn clamp_range(text: &str, start: u64, end: u64) -> Range<usize> {
    let start = clamp_char_boundary(text, to_usize(start));
    let end = clamp_char_boundary(text, to_usize(end));
    if start <= end { start..end } else { end..start }
}

const fn encode_style_bits(style: InlineStyle) -> u32 {
    let mut bits = STYLE_NONE;
    if style.contains(InlineStyle::STRONG) {
        bits |= STYLE_STRONG;
    }
    if style.contains(InlineStyle::EMPHASIS) {
        bits |= STYLE_EMPHASIS;
    }
    if style.contains(InlineStyle::STRIKETHROUGH) {
        bits |= STYLE_STRIKETHROUGH;
    }
    if style.contains(InlineStyle::CODE) {
        bits |= STYLE_CODE;
    }
    if style.contains(InlineStyle::LINK) {
        bits |= STYLE_LINK;
    }
    if style.contains(InlineStyle::HIGHLIGHT) {
        bits |= STYLE_HIGHLIGHT;
    }
    if style.contains(InlineStyle::MATH) {
        bits |= STYLE_MATH;
    }
    if style.contains(InlineStyle::MARKER) {
        bits |= STYLE_MARKER;
    }
    if style.contains(InlineStyle::HTML) {
        bits |= STYLE_HTML;
    }
    if style.contains(InlineStyle::FOOTNOTE) {
        bits |= STYLE_FOOTNOTE;
    }
    if style.contains(InlineStyle::IMAGE) {
        bits |= STYLE_IMAGE;
    }
    if style.contains(InlineStyle::TASK_DONE) {
        bits |= STYLE_TASK_DONE;
    }
    if style.contains(InlineStyle::ALERT_TITLE) {
        bits |= STYLE_ALERT_TITLE;
    }
    if style.contains(InlineStyle::LABEL) {
        bits |= STYLE_LABEL;
    }
    if style.contains(InlineStyle::MISSPELLED) {
        bits |= STYLE_MISSPELLED;
    }
    if style.contains(InlineStyle::TAG) {
        bits |= STYLE_TAG;
    }
    if style.contains(InlineStyle::GRAMMAR) {
        bits |= STYLE_GRAMMAR;
    }
    if style.contains(InlineStyle::STYLE) {
        bits |= STYLE_STYLE;
    }
    if style.contains(InlineStyle::ADJECTIVE) {
        bits |= STYLE_ADJECTIVE;
    }
    if style.contains(InlineStyle::NOUN) {
        bits |= STYLE_NOUN;
    }
    if style.contains(InlineStyle::ADVERB) {
        bits |= STYLE_ADVERB;
    }
    if style.contains(InlineStyle::VERB) {
        bits |= STYLE_VERB;
    }
    if style.contains(InlineStyle::CONJUNCTION) {
        bits |= STYLE_CONJUNCTION;
    }
    if style.contains(InlineStyle::NOTED) {
        bits |= STYLE_NOTED;
    }
    bits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_bytes_round_trips_crlf_and_tracks_dirty() {
        let raw = b"# Title\r\n\r\nHello world\r\n".to_vec();
        let session = FocalSession::from_bytes(raw.clone());
        assert_eq!(session.encode_for_save(), raw);
        assert!(!session.status().is_dirty);

        assert!(session.set_selection(11, 16, false));
        let outcome = session.apply(FfiCommand::Bold);
        assert!(outcome.text_changed);
        assert!(outcome.is_dirty);
        assert_eq!(session.text(), "# Title\r\n\r\n**Hello** world\r\n");

        let undone = session.apply(FfiCommand::Undo);
        assert!(undone.text_changed);
        assert_eq!(session.encode_for_save(), raw);

        session.mark_saved();
        assert!(!session.status().is_dirty);
    }

    #[test]
    fn line_views_expose_headings_styles_and_focus_dimming() {
        let session = FocalSession::from_bytes(b"# Heading\n\nSome **bold** text\n".to_vec());
        session.set_selection(0, 0, false);

        let views = session.line_views();
        assert_eq!(views.len(), 4);
        assert_eq!(views[0].heading_level, 1);
        assert_eq!(views[0].text, "# Heading");
        assert!(!views[0].dimmed);

        // Caret is on line 0, so markers on line 2 are hidden and "bold" has STYLE_STRONG.
        assert_eq!(views[2].text, "Some bold text");
        assert!(
            views[2]
                .runs
                .iter()
                .any(|r| r.style_bits & STYLE_STRONG != 0)
        );
        assert!(!views[2].dimmed);

        // Toggle focus mode: line 0 stays bright, line 2 is dimmed.
        session.apply(FfiCommand::ToggleFocusMode);
        let focused_views = session.line_views();
        assert!(!focused_views[0].dimmed);
        assert!(focused_views[2].dimmed);
        assert!(session.status().focus_mode);
    }

    #[test]
    fn status_and_formatting_commands_work_end_to_end() {
        let session = FocalSession::new_untitled();
        session.apply(FfiCommand::InsertText {
            text: "hello world".to_owned(),
        });
        assert_eq!(session.text(), "hello world");

        session.set_selection(0, 5, false);
        session.apply(FfiCommand::Bold);
        session.apply(FfiCommand::ToggleQuote);
        assert_eq!(session.text(), "> **hello** world");

        // Place caret inside "hello"
        session.set_selection(5, 5, false);
        let status = session.status();
        assert_eq!(status.words, 2);
        assert_eq!(status.heading, 0);
        assert!(status.is_bold);
        assert!(!status.is_italic);
        assert!(status.is_quote);
        assert!(status.is_dirty);
    }

    #[test]
    fn replace_range_and_paste_commands_work() {
        let session = FocalSession::from_bytes(b"click here".to_vec());
        session.set_selection(6, 10, false);
        session.apply(FfiCommand::Paste {
            plain: "https://example.com".to_owned(),
            html: None,
        });
        assert_eq!(session.text(), "click [here](https://example.com)");

        let outcome = session.apply(FfiCommand::ReplaceRange {
            start: 0,
            end: 5,
            text: "open".to_owned(),
            selection_start: 4,
            selection_end: 4,
        });
        assert!(outcome.text_changed);
        assert_eq!(session.text(), "open [here](https://example.com)");
        assert_eq!(session.selection(), FfiRange { start: 4, end: 4 });
    }

    #[test]
    fn heading_list_and_editing_commands_work() {
        let session = FocalSession::new_untitled();
        session.apply(FfiCommand::InsertText {
            text: "Title".to_owned(),
        });
        session.apply(FfiCommand::SetHeading { level: 2 });
        assert_eq!(session.text(), "## Title");
        assert_eq!(session.status().heading, 2);

        session.apply(FfiCommand::PlainNewline);
        session.apply(FfiCommand::InsertText {
            text: "item".to_owned(),
        });
        session.apply(FfiCommand::ToggleBullets);
        assert_eq!(session.text(), "## Title\n- item");

        session.apply(FfiCommand::Newline);
        assert_eq!(session.text(), "## Title\n- item\n- ");

        session.apply(FfiCommand::Backspace);
        assert_eq!(session.text(), "## Title\n- item\n");
    }
}
