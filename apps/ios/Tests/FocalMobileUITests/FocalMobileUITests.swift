import Foundation
import Testing
import UIKit
import FocalCore
@testable import FocalMobileUI

@Suite("FocalMobileUI Tests")
struct FocalMobileUITests {

    @Test("UTF-16 <-> UTF-8 offset conversion handles emoji, CJK, and CRLF")
    @MainActor
    func utf16Utf8RoundTrip() {
        let sample = "Hi 👋 世界\r\n**bold**"
        for utf16Offset in 0...sample.utf16.count {
            // Skip splitting a UTF-16 surrogate pair
            let idx = sample.utf16.index(sample.utf16.startIndex, offsetBy: utf16Offset)
            if idx.samePosition(in: sample) == nil { continue }
            let byteOffset = FocalEditorViewModel.utf8ByteOffset(forUtf16Offset: utf16Offset, in: sample)
            let roundTripped = FocalEditorViewModel.utf16Offset(forUtf8ByteOffset: byteOffset, in: sample)
            #expect(roundTripped == utf16Offset)
        }
    }

    @Test("ViewModel edits, bolds, undoes, and preserves exact CRLF bytes")
    @MainActor
    func viewModelRoundTripAndFormatting() {
        let original = Data("# Hello\r\n\r\nworld\r\n".utf8)
        let vm = FocalEditorViewModel(bytes: original)
        #expect(!vm.status.isDirty)
        #expect(vm.encodeForSave() == original)

        // Select "world"
        let worldRange = (vm.text as NSString).range(of: "world")
        vm.updateSelection(worldRange)
        vm.apply(.bold)
        #expect(vm.text == "# Hello\r\n\r\n**world**\r\n")
        #expect(vm.status.isDirty)

        vm.apply(.undo)
        #expect(vm.text == "# Hello\r\n\r\nworld\r\n")
        #expect(vm.encodeForSave() == original)
    }

    @Test("MarkdownStyler styles headings, bold, markers, and Focus Mode dimming")
    @MainActor
    func stylerAppliesHeadingAndFocusDimming() {
        let vm = FocalEditorViewModel(text: "# Title 👋\r\n\r\nSome **bold 世界** text.")
        vm.updateSelection(NSRange(location: 0, length: 0))
        vm.apply(.toggleFocusMode)

        let styled = MarkdownStyler.attributedString(
            text: vm.text,
            sourceLines: vm.sourceLines,
            isDark: true,
            baseFontSize: 16
        )
        #expect(styled.string == vm.text)

        // Heading line should have larger font than body
        let titleLoc = (vm.text as NSString).range(of: "Title").location
        let bodyLoc = (vm.text as NSString).range(of: "Some").location
        let boldLoc = (vm.text as NSString).range(of: "bold").location
        let titleFont = styled.attribute(.font, at: titleLoc, effectiveRange: nil) as? UIFont
        let bodyFont = styled.attribute(.font, at: bodyLoc, effectiveRange: nil) as? UIFont
        let boldFont = styled.attribute(.font, at: boldLoc, effectiveRange: nil) as? UIFont
        #expect((titleFont?.pointSize ?? 0) > (bodyFont?.pointSize ?? 0))
        #expect(boldFont?.fontDescriptor.symbolicTraits.contains(.traitBold) == true)

        // Focus Mode in dark mode dims non-focused body paragraph to 0.50 alpha
        let bodyColor = styled.attribute(.foregroundColor, at: bodyLoc, effectiveRange: nil) as? UIColor
        var alpha: CGFloat = 0
        bodyColor?.getRed(nil, green: nil, blue: nil, alpha: &alpha)
        #expect(abs(alpha - 0.50) < 0.02)
    }
}
