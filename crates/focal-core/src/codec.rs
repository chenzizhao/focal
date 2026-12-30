//! Pure document encoding and dirty-state model, independent of filesystem I/O
//! and UI toolkits.
//!
//! [`DocumentState`] tracks how a document's bytes are encoded, which buffer
//! version was last saved, and any save-time notice (such as upgrading an
//! encoding to UTF-8 when new characters cannot be represented).

use crate::encoding::{self, Encoding, Format};

/// Encoding, dirty-tracking, and save-notice state for an open document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocumentState {
    /// How the file stores its text.
    pub format: Format,
    /// The buffer version that matches the file on disk.
    pub saved_version: u64,
    /// Something the last save had to change, to tell the user.
    pub notice: Option<String>,
}

impl DocumentState {
    /// Decodes `bytes` into text and returns a clean `DocumentState` at version 0.
    pub fn from_bytes(bytes: &[u8]) -> (Self, String) {
        let (text, format) = encoding::decode(bytes);
        (
            Self {
                format,
                saved_version: 0,
                notice: None,
            },
            text,
        )
    }

    /// A clean untitled document stored as plain UTF-8.
    pub const fn untitled() -> Self {
        Self {
            format: Format {
                encoding: Encoding::Utf8,
                bom: false,
                cr_only: false,
            },
            saved_version: 0,
            notice: None,
        }
    }

    /// An untitled document whose text is in no file yet, such as text piped
    /// into Focal: unsaved from the start.
    pub const fn unsaved() -> Self {
        let mut state = Self::untitled();
        state.saved_version = u64::MAX;
        state
    }

    /// Whether the buffer at `current_version` differs from the last saved version.
    pub const fn is_dirty(&self, current_version: u64) -> bool {
        current_version != self.saved_version
    }

    /// How the file is stored, when it is not plain UTF-8: its encoding and
    /// classic Mac line endings.
    pub fn storage_note(&self) -> Option<String> {
        let notes: Vec<&str> = [
            self.format.name(),
            self.format.cr_only.then_some("CR line endings"),
        ]
        .into_iter()
        .flatten()
        .collect();
        (!notes.is_empty()).then(|| notes.join(" · "))
    }

    /// Encodes `text` according to `self.format`. If the current encoding cannot
    /// represent every character, upgrades `self.format` to UTF-8 (preserving
    /// `cr_only`), records a user-facing notice in `self.notice`, and encodes as
    /// UTF-8.
    pub fn encode_for_save(&mut self, text: &str) -> Vec<u8> {
        if let Some(bytes) = encoding::encode(text, &self.format) {
            bytes
        } else {
            let name = self.format.name().unwrap_or("its encoding");
            self.notice = Some(format!(
                "Saved as UTF-8: {name} cannot hold every character of the text."
            ));
            self.format = Format {
                cr_only: self.format.cr_only,
                ..Format::default()
            };
            encoding::encode(text, &self.format).unwrap_or_else(|| text.as_bytes().to_vec())
        }
    }

    /// Records that `version` has been persisted.
    pub const fn mark_saved(&mut self, version: u64) {
        self.saved_version = version;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_and_crlf_round_trip_byte_for_byte() {
        let original =
            b"# Title\r\n\r\n\ttabs  and trailing spaces  \r\nno final newline \xe2\x80\x94 \xc3\xbcn\xc3\xafc\xc3\xb6d\xc3\xa9";
        let (mut state, text) = DocumentState::from_bytes(original);
        assert_eq!(state.format, Format::default());
        assert_eq!(state.saved_version, 0);
        assert_eq!(state.notice, None);
        assert!(!state.is_dirty(0));
        assert_eq!(state.encode_for_save(&text), original);
        assert_eq!(state.notice, None);
    }

    #[test]
    fn cr_only_round_trips_byte_for_byte() {
        let original = b"first line\rsecond line\r";
        let (mut state, text) = DocumentState::from_bytes(original);
        assert_eq!(text, "first line\nsecond line\n");
        assert!(state.format.cr_only);
        assert_eq!(state.encode_for_save(&text), original);
        assert_eq!(state.notice, None);
    }

    #[test]
    fn windows_1252_round_trips_and_keeps_encoding_for_representable_edits() {
        let (mut state, text) = DocumentState::from_bytes(b"caf\xe9\n");
        assert_eq!(text, "café\n");
        assert_eq!(state.format.encoding, Encoding::Windows1252);
        assert_eq!(state.format.name(), Some("Windows-1252"));

        let saved = state.encode_for_save("café!\n");
        assert_eq!(saved, b"caf\xe9!\n");
        assert_eq!(state.format.encoding, Encoding::Windows1252);
        assert_eq!(state.notice, None);
    }

    #[test]
    fn windows_1252_upgrades_to_utf8_with_notice_on_unmappable_char() {
        let (mut state, _) = DocumentState::from_bytes(b"caf\xe9\n");
        let saved = state.encode_for_save("café ✓\n");
        assert_eq!(saved, "café ✓\n".as_bytes());
        assert_eq!(state.format.encoding, Encoding::Utf8);
        assert!(!state.format.bom);
        assert!(!state.format.cr_only);
        assert_eq!(
            state.notice.as_deref(),
            Some("Saved as UTF-8: Windows-1252 cannot hold every character of the text.")
        );
    }

    #[test]
    fn windows_1252_upgrade_preserves_cr_only_line_endings() {
        let (mut state, text) = DocumentState::from_bytes(b"caf\xe9\rline2\r");
        assert_eq!(text, "café\nline2\n");
        assert!(state.format.cr_only);

        let saved = state.encode_for_save("café ✓\nline2\n");
        assert_eq!(saved, "café ✓\rline2\r".as_bytes());
        assert_eq!(state.format.encoding, Encoding::Utf8);
        assert!(state.format.cr_only);
        assert_eq!(
            state.notice.as_deref(),
            Some("Saved as UTF-8: Windows-1252 cannot hold every character of the text.")
        );
    }

    #[test]
    fn storage_note_formats_non_default_storage_details() {
        let plain = DocumentState::untitled();
        assert_eq!(plain.storage_note(), None);

        let (utf8_bom, _) = DocumentState::from_bytes(b"\xEF\xBB\xBFhello\n");
        assert_eq!(utf8_bom.storage_note().as_deref(), Some("UTF-8 with BOM"));

        let (cr_only, _) = DocumentState::from_bytes(b"one\rtwo\r");
        assert_eq!(cr_only.storage_note().as_deref(), Some("CR line endings"));

        let (win1252_cr, _) = DocumentState::from_bytes(b"caf\xe9\rline2\r");
        assert_eq!(
            win1252_cr.storage_note().as_deref(),
            Some("Windows-1252 · CR line endings")
        );

        let (utf16, _) = DocumentState::from_bytes(b"\xFF\xFEh\x00i\x00");
        assert_eq!(utf16.storage_note().as_deref(), Some("UTF-16"));
    }

    #[test]
    fn is_dirty_and_mark_saved_track_buffer_version() {
        let mut state = DocumentState::untitled();
        assert!(!state.is_dirty(0));
        assert!(state.is_dirty(1));

        state.mark_saved(1);
        assert!(!state.is_dirty(1));
        assert!(state.is_dirty(2));
        assert!(state.is_dirty(0));
    }

    #[test]
    fn untitled_is_clean_at_zero_while_unsaved_is_dirty_at_zero() {
        let untitled = DocumentState::untitled();
        assert_eq!(untitled.saved_version, 0);
        assert_eq!(untitled.format, Format::default());
        assert_eq!(untitled.notice, None);
        assert!(!untitled.is_dirty(0));

        let mut unsaved = DocumentState::unsaved();
        assert_eq!(unsaved.saved_version, u64::MAX);
        assert_eq!(unsaved.format, Format::default());
        assert_eq!(unsaved.notice, None);
        assert!(unsaved.is_dirty(0));

        unsaved.mark_saved(0);
        assert!(!unsaved.is_dirty(0));
    }
}
