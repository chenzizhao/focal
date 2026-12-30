import Foundation
import SwiftUI
import FocalCore

/// Sample Markdown document showcasing Focal's live typography, focus mode,
/// inline styles, lists, quotes, and code.
public let focalSampleDocument = """
# Focal for iPhone & iPad

A quiet, native Markdown editor powered by **focal-core** in Rust and rendered with SwiftUI + TextKit 2.

## Why a Shared Core Works

- **Byte-for-byte fidelity**: opening and saving preserves exact encoding and line endings.
- _Live Markdown styling_: syntax markers fade quietly when your caret moves away.
- `Focus Mode`: dims surrounding paragraphs so you stay on the current thought.
- Supports ==highlights==, ~~strikethrough~~, and [smart links](https://github.com/chenzizhao/focal).

> Keep the editing brain in one place, and let each Apple platform feel completely native.

### Checklist
- [x] Extract headless `EditorSession` into `focal-core`
- [x] Verify 100% macOS GPUI parity
- [x] Bridge to Swift via UniFFI (`FocalCore`)
- [ ] Run iOS & iPadOS MVP on Simulator
"""

/// Observable bridge between SwiftUI/TextKit 2 and Rust's `FocalSession`.
@MainActor
public final class FocalEditorViewModel: ObservableObject {
    private let session: FocalSession

    @Published public private(set) var text: String
    @Published public private(set) var selection: NSRange
    @Published public private(set) var sourceLines: [FfiSourceLine]
    @Published public private(set) var status: FfiStatus
    @Published public private(set) var revision: UInt64 = 0
    /// True while typing in Focus Mode to hide top and bottom chrome.
    @Published public var isChromeHidden: Bool = false

    public init(bytes: Data) {
        self.session = FocalSession.fromBytes(bytes: bytes)
        let currentText = session.text()
        self.text = currentText
        self.selection = Self.utf16Range(from: session.selection(), in: currentText)
        self.sourceLines = session.sourceLines()
        self.status = session.status()
    }

    public convenience init(text: String) {
        self.init(bytes: Data(text.utf8))
    }

    public static func sample() -> FocalEditorViewModel {
        FocalEditorViewModel(text: focalSampleDocument)
    }

    public func apply(_ command: FfiCommand) {
        let outcome = session.apply(command: command)
        syncFromSession(bumpRevision: outcome.textChanged || outcome.selectionChanged || command == .toggleFocusMode)
        if !status.focusMode {
            isChromeHidden = false
        } else if outcome.textChanged {
            switch command {
            case .insertText, .replaceRange, .backspace, .delete, .deleteWordBack, .newline, .plainNewline:
                isChromeHidden = true
            default:
                break
            }
        }
    }

    public func revealChrome() {
        if isChromeHidden {
            isChromeHidden = false
        }
    }

    /// Replaces a UTF-16 `NSRange` (as reported by `UITextView` / `NSTextView`)
    /// with `replacement`, keeping `FocalSession` as the single source of truth.
    public func replaceText(in nsRange: NSRange, with replacement: String) {
        let byteRange = Self.utf8Range(from: nsRange, in: text)
        let newCaretByte = byteRange.start + UInt64(replacement.utf8.count)
        let outcome = session.apply(
            command: .replaceRange(
                start: byteRange.start,
                end: byteRange.end,
                text: replacement,
                selectionStart: newCaretByte,
                selectionEnd: newCaretByte
            )
        )
        syncFromSession(bumpRevision: outcome.textChanged || outcome.selectionChanged)
        if outcome.textChanged && status.focusMode {
            isChromeHidden = true
        }
    }

    /// Updates the caret/selection from a UTF-16 `NSRange`.
    public func updateSelection(_ nsRange: NSRange) {
        let byteRange = Self.utf8Range(from: nsRange, in: text)
        let changed = session.setSelection(start: byteRange.start, end: byteRange.end, reversed: false)
        if changed {
            syncFromSession(bumpRevision: false)
        }
    }

    public func encodeForSave() -> Data {
        session.encodeForSave()
    }

    public func markSaved() {
        session.markSaved()
        status = session.status()
    }

    private func syncFromSession(bumpRevision: Bool) {
        let updatedText = session.text()
        self.text = updatedText
        self.selection = Self.utf16Range(from: session.selection(), in: updatedText)
        self.sourceLines = session.sourceLines()
        self.status = session.status()
        if bumpRevision {
            self.revision &+= 1
        }
    }

    // MARK: - UTF-8 <-> UTF-16 offset conversion

    public nonisolated static func utf16Range(from byteRange: FfiRange, in text: String) -> NSRange {
        let start = utf16Offset(forUtf8ByteOffset: Int(byteRange.start), in: text)
        let end = utf16Offset(forUtf8ByteOffset: Int(byteRange.end), in: text)
        return NSRange(location: start, length: max(0, end - start))
    }

    public nonisolated static func utf8Range(from nsRange: NSRange, in text: String) -> FfiRange {
        let start = utf8ByteOffset(forUtf16Offset: nsRange.location, in: text)
        let end = utf8ByteOffset(forUtf16Offset: nsRange.location + nsRange.length, in: text)
        return FfiRange(start: UInt64(start), end: UInt64(end))
    }

    public nonisolated static func utf16Offset(forUtf8ByteOffset byteOffset: Int, in text: String) -> Int {
        let clamped = max(0, min(byteOffset, text.utf8.count))
        let utf8Index = text.utf8.index(text.utf8.startIndex, offsetBy: clamped)
        let stringIndex = utf8Index.samePosition(in: text) ?? text.endIndex
        return text.utf16.distance(from: text.utf16.startIndex, to: stringIndex)
    }

    public nonisolated static func utf8ByteOffset(forUtf16Offset utf16Offset: Int, in text: String) -> Int {
        let clamped = max(0, min(utf16Offset, text.utf16.count))
        let utf16Index = text.utf16.index(text.utf16.startIndex, offsetBy: clamped)
        let stringIndex = utf16Index.samePosition(in: text) ?? text.endIndex
        return text.utf8.distance(from: text.utf8.startIndex, to: stringIndex)
    }
}
