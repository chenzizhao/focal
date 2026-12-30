import Foundation
import Testing
import FocalCore

@Suite("FocalCore FFI Tests")
struct FocalCoreTests {
    @Test("fromBytes round-trips CRLF bytes and tracks dirty state across undo")
    func roundTripBytesAndUndo() {
        let original = Data("# Title\r\n\r\nhello world\r\n".utf8)
        let session = FocalSession.fromBytes(bytes: original)
        #expect(!session.status().isDirty)
        #expect(session.encodeForSave() == original)

        _ = session.setSelection(start: 11, end: 16, reversed: false)
        let bold = session.apply(command: .bold)
        #expect(bold.textChanged)
        #expect(bold.isDirty)
        #expect(session.text() == "# Title\r\n\r\n**hello** world\r\n")

        _ = session.apply(command: .undo)
        #expect(session.text() == "# Title\r\n\r\nhello world\r\n")
        #expect(session.encodeForSave() == original)

        session.markSaved()
        #expect(!session.status().isDirty)
    }

    @Test("Typing, bold, sourceLines, status, and focus dimming")
    func typingSourceLinesAndFocus() {
        let session = FocalSession.newUntitled()
        _ = session.apply(command: .insertText(text: "# Heading\n\n- **bold** item\n"))
        _ = session.setSelection(start: 0, end: 0, reversed: false)

        let lines = session.sourceLines()
        #expect(lines.count >= 3)
        #expect(lines[0].headingLevel == 1)
        #expect(lines[0].caretOnLine)
        #expect(lines[2].contentStart - lines[2].start == 2)
        #expect(lines[2].runs.contains { $0.styles.contains(.strong) })

        _ = session.apply(command: .toggleFocusMode)
        let focused = session.sourceLines()
        #expect(!focused[0].dimmed)
        #expect(focused[2].dimmed)
        #expect(session.status().focusMode)
    }

    @Test("Smart paste and replaceRange")
    func smartPasteAndReplaceRange() {
        let session = FocalSession.fromBytes(bytes: Data("visit site".utf8))
        _ = session.setSelection(start: 6, end: 10, reversed: false)
        _ = session.apply(command: .paste(plain: "https://example.com", html: nil))
        #expect(session.text() == "visit [site](https://example.com)")

        let replaced = session.apply(
            command: .replaceRange(
                start: 0,
                end: 5,
                text: "open",
                selectionStart: 4,
                selectionEnd: 4
            )
        )
        #expect(replaced.textChanged)
        #expect(session.text() == "open [site](https://example.com)")
        #expect(session.selection() == FfiRange(start: 4, end: 4))
    }
}
