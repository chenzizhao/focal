import Foundation
import Testing
@testable import FocalCore

@Suite("FocalCore FFI Tests")
struct FocalCoreTests {
    @Test("fromBytes round-trips CRLF bytes and tracks dirty state across undo")
    func fromBytesRoundTripAndUndo() {
        let raw = Data("# Title\r\n\r\nHello world\r\n".utf8)
        let session = FocalSession.fromBytes(bytes: raw)

        #expect(session.encodeForSave() == raw)
        #expect(!session.status().isDirty)

        // Select "Hello" and toggle bold.
        #expect(session.setSelection(start: 11, end: 16, reversed: false))
        let boldOutcome = session.apply(command: .bold)
        #expect(boldOutcome.textChanged)
        #expect(boldOutcome.isDirty)
        #expect(session.text() == "# Title\r\n\r\n**Hello** world\r\n")

        // Undo restores the original bytes byte-for-byte.
        let undoOutcome = session.apply(command: .undo)
        #expect(undoOutcome.textChanged)
        #expect(session.text() == "# Title\r\n\r\nHello world\r\n")
        #expect(session.encodeForSave() == raw)

        session.markSaved()
        #expect(!session.status().isDirty)
    }

    @Test("Typing, bold, lineViews, status, and focus dimming")
    func typingBoldLineViewsAndStatus() {
        let session = FocalSession.newUntitled()
        let typed = session.apply(command: .insertText(text: "# Note\n\nhello world"))
        #expect(typed.textChanged)
        #expect(session.text() == "# Note\n\nhello world")

        // Select "hello" on line 2 and wrap in bold.
        #expect(session.setSelection(start: 8, end: 13, reversed: false))
        _ = session.apply(command: .bold)
        #expect(session.text() == "# Note\n\n**hello** world")

        // Move caret to line 0 so line 2 hides its `**` markers.
        #expect(session.setSelection(start: 0, end: 0, reversed: false))
        let views = session.lineViews()
        #expect(views.count == 3)
        #expect(views[0].headingLevel == 1)
        #expect(views[0].text == "# Note")
        #expect(views[2].text == "hello world")
        #expect(views[2].runs.contains { $0.styles.contains(.strong) })

        // Status at caret on line 0.
        let headStatus = session.status()
        #expect(headStatus.heading == 1)
        #expect(headStatus.words == 3)
        #expect(!headStatus.isBold)

        // Move caret inside "hello" on line 2.
        #expect(session.setSelection(start: 11, end: 11, reversed: false))
        let bodyStatus = session.status()
        #expect(bodyStatus.heading == 0)
        #expect(bodyStatus.isBold)

        // Toggle focus mode: line 2 stays bright, line 0 is dimmed.
        _ = session.apply(command: .toggleFocusMode)
        let focusedViews = session.lineViews()
        #expect(focusedViews[0].dimmed)
        #expect(!focusedViews[2].dimmed)
        #expect(session.status().focusMode)
    }

    @Test("Smart paste and replaceRange")
    func pasteAndReplaceRange() {
        let session = FocalSession.fromBytes(bytes: Data("click here".utf8))
        #expect(session.setSelection(start: 6, end: 10, reversed: false))
        _ = session.apply(command: .paste(plain: "https://example.com", html: nil))
        #expect(session.text() == "click [here](https://example.com)")

        let outcome = session.apply(
            command: .replaceRange(
                start: 0,
                end: 5,
                text: "visit",
                selectionStart: 5,
                selectionEnd: 5
            )
        )
        #expect(outcome.textChanged)
        #expect(session.text() == "visit [here](https://example.com)")
        #expect(session.selection() == FfiRange(start: 5, end: 5))
    }
}
