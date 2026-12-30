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

/// A UTF-8 byte range in the document buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Record)]
pub struct FfiRange {
    pub start: u64,
    pub end: u64,
}

/// One styled run within a source line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Record)]
pub struct FfiStyleRun {
    pub len: u64,
    pub style_bits: u32,
}

/// One raw source line with exact byte offsets and style runs (keeping all
/// Markdown markers in place tagged with `InlineStyle::MARKER`), for native
/// text views (`UITextView`) that edit the source buffer directly.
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

    /// Creates a session from raw file bytes, preserving original encoding and
    /// line endings for byte-exact saves.
    #[uniffi::constructor]
    #[allow(clippy::needless_pass_by_value)]
    pub fn from_bytes(bytes: Vec<u8>) -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(EditorSession::from_bytes(&bytes)),
        })
    }

    /// Returns the full document text.
    pub fn text(&self) -> String {
        self.lock().text().to_owned()
    }

    /// Returns the current selection as UTF-8 byte offsets.
    pub fn selection(&self) -> FfiRange {
        to_ffi_range(&self.lock().selection())
    }

    /// Updates the selection (clamped to valid UTF-8 character boundaries).
    pub fn set_selection(&self, start: u64, end: u64, reversed: bool) -> bool {
        let mut session = self.lock();
        let text = session.text();
        let start = clamp_char_boundary(text, to_usize(start));
        let end = clamp_char_boundary(text, to_usize(end));
        let range = if start <= end { start..end } else { end..start };
        session.set_selection(range, reversed)
    }

    /// Applies an editing or formatting command and returns the updated state.
    pub fn apply(&self, command: FfiCommand) -> FfiEditOutcome {
        let mut session = self.lock();
        let mapped = match command {
            FfiCommand::InsertText { text } => Command::InsertText(text),
            FfiCommand::ReplaceRange {
                start,
                end,
                text,
                selection_start,
                selection_end,
            } => {
                let current = session.text();
                let r_start = clamp_char_boundary(current, to_usize(start));
                let r_end = clamp_char_boundary(current, to_usize(end));
                let range = if r_start <= r_end {
                    r_start..r_end
                } else {
                    r_end..r_start
                };
                let new_len = current.len().saturating_sub(range.len()) + text.len();
                let s_start = to_usize(selection_start).min(new_len);
                let s_end = to_usize(selection_end).min(new_len);
                let selection = if s_start <= s_end {
                    s_start..s_end
                } else {
                    s_end..s_start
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
        let outcome = session.apply(mapped);
        FfiEditOutcome {
            text_changed: outcome.text_changed,
            selection_changed: outcome.selection_changed,
            selection: to_ffi_range(&session.selection()),
            version: session.version(),
            is_dirty: session.is_dirty(),
        }
    }

    /// Returns source-aligned style runs for every line in the raw document,
    /// keeping all Markdown markers in place (tagged with `InlineStyle::MARKER`)
    /// so native `UITextView` buffers stay 1:1 with source offsets.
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
                        style_bits: run.style.bits(),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_bytes_round_trips_crlf_and_tracks_dirty() {
        let original = b"# Hello\r\n\r\nworld\r\n".to_vec();
        let session = FocalSession::from_bytes(original.clone());
        assert!(!session.status().is_dirty);
        assert_eq!(session.encode_for_save(), original);

        assert!(session.set_selection(11, 16, false));
        let bold = session.apply(FfiCommand::Bold);
        assert!(bold.text_changed);
        assert!(bold.is_dirty);
        assert_eq!(session.text(), "# Hello\r\n\r\n**world**\r\n");

        let undone = session.apply(FfiCommand::Undo);
        assert!(undone.text_changed);
        assert_eq!(session.text(), "# Hello\r\n\r\nworld\r\n");
        assert_eq!(session.encode_for_save(), original);

        session.mark_saved();
        assert!(!session.status().is_dirty);
    }

    #[test]
    fn source_lines_expose_headings_prefixes_styles_and_focus_dimming() {
        let session = FocalSession::from_bytes(b"# Heading\n\n- **bold** item\n".to_vec());
        session.set_selection(0, 0, false);

        let lines = session.source_lines();
        assert_eq!(lines[0].heading_level, 1);
        assert!(!lines[0].dimmed);
        assert!(lines[0].caret_on_line);
        // Bullet line has a 2-byte "- " prefix before content_start.
        assert_eq!(lines[2].content_start - lines[2].start, 2);
        assert!(
            lines[2]
                .runs
                .iter()
                .any(|r| (r.style_bits & InlineStyle::STRONG.bits()) != 0)
        );

        session.apply(FfiCommand::ToggleFocusMode);
        let focused = session.source_lines();
        assert!(!focused[0].dimmed);
        assert!(focused[2].dimmed);
    }

    #[test]
    fn status_and_formatting_commands_work_end_to_end() {
        let session = FocalSession::new_untitled();
        session.apply(FfiCommand::InsertText {
            text: "hello world".to_owned(),
        });
        session.set_selection(0, 5, false);
        session.apply(FfiCommand::Bold);
        session.apply(FfiCommand::ToggleQuote);
        assert_eq!(session.text(), "> **hello** world");

        session.set_selection(5, 5, false);
        let status = session.status();
        assert_eq!(status.words, 2);
        assert!(status.is_bold);
        assert!(status.is_quote);
    }

    #[test]
    fn replace_range_and_paste_commands_work() {
        let session = FocalSession::from_bytes(b"visit site".to_vec());
        session.set_selection(6, 10, false);
        session.apply(FfiCommand::Paste {
            plain: "https://example.com".to_owned(),
            html: None,
        });
        assert_eq!(session.text(), "visit [site](https://example.com)");

        session.apply(FfiCommand::ReplaceRange {
            start: 0,
            end: 5,
            text: "open".to_owned(),
            selection_start: 4,
            selection_end: 4,
        });
        assert_eq!(session.text(), "open [site](https://example.com)");
        assert_eq!(session.selection(), FfiRange { start: 4, end: 4 });
    }
}
