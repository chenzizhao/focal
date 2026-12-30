import Foundation
import UIKit
import FocalCore

/// Theme palette matching Focal's minimal light/dark look (including brighter
/// 0.50 dimmed-text opacity in dark Focus Mode vs 0.30 in light mode).
public struct FocalPalette: Sendable {
    public let isDark: Bool

    public init(isDark: Bool) {
        self.isDark = isDark
    }

    public var background: UIColor {
        isDark
            ? UIColor(red: 0.11, green: 0.11, blue: 0.12, alpha: 1.0)
            : UIColor(red: 0.99, green: 0.99, blue: 0.985, alpha: 1.0)
    }

    public var text: UIColor {
        isDark
            ? UIColor(red: 0.91, green: 0.91, blue: 0.92, alpha: 1.0)
            : UIColor(red: 0.13, green: 0.13, blue: 0.14, alpha: 1.0)
    }

    public var marker: UIColor {
        isDark
            ? UIColor(red: 0.48, green: 0.49, blue: 0.52, alpha: 1.0)
            : UIColor(red: 0.65, green: 0.66, blue: 0.69, alpha: 1.0)
    }

    public var link: UIColor {
        isDark
            ? UIColor(red: 0.43, green: 0.68, blue: 0.98, alpha: 1.0)
            : UIColor(red: 0.08, green: 0.42, blue: 0.80, alpha: 1.0)
    }

    public var codeBackground: UIColor {
        isDark
            ? UIColor(white: 1.0, alpha: 0.09)
            : UIColor(white: 0.0, alpha: 0.055)
    }

    public var highlightBackground: UIColor {
        isDark
            ? UIColor(red: 0.72, green: 0.58, blue: 0.12, alpha: 0.36)
            : UIColor(red: 1.0, green: 0.92, blue: 0.46, alpha: 0.55)
    }

    /// Focal's dimmed-text opacity in Focus Mode (0.50 dark, 0.30 light).
    public var focusDimAlpha: CGFloat {
        isDark ? 0.50 : 0.30
    }
}

/// Linear UTF-8 byte -> UTF-16 offset cursor that advances monotonically across
/// `String.UnicodeScalarView` in O(N) total time.
private struct Utf16Cursor {
    private let scalars: String.UnicodeScalarView
    private let utf8Count: Int
    private(set) var byteOffset: Int = 0
    private(set) var utf16Offset: Int = 0
    private var index: String.UnicodeScalarView.Index

    init(text: String) {
        self.scalars = text.unicodeScalars
        self.utf8Count = text.utf8.count
        self.index = text.unicodeScalars.startIndex
    }

    mutating func advance(toByte target: Int) -> Int {
        let clamped = max(0, min(target, utf8Count))
        if clamped < byteOffset {
            byteOffset = 0
            utf16Offset = 0
            index = scalars.startIndex
        }
        while byteOffset < clamped && index < scalars.endIndex {
            let scalar = scalars[index]
            let scalarBytes = scalar.utf8.count
            if byteOffset + scalarBytes > clamped {
                break
            }
            byteOffset += scalarBytes
            utf16Offset += scalar.utf16.count
            scalars.formIndex(after: &index)
        }
        return utf16Offset
    }
}

/// Converts `focal-core`'s source-aligned `FfiSourceLine` runs into a styled
/// `NSAttributedString` for TextKit 2 (`UITextView`).
public enum MarkdownStyler {
    public static func attributedString(
        text: String,
        sourceLines: [FfiSourceLine],
        isDark: Bool,
        baseFontSize: CGFloat = 17
    ) -> NSAttributedString {
        let palette = FocalPalette(isDark: isDark)
        let baseFont = proseFont(size: baseFontSize, bold: false, italic: false)
        let paragraph = NSMutableParagraphStyle()
        paragraph.lineHeightMultiple = 1.45
        paragraph.paragraphSpacing = 4

        let result = NSMutableAttributedString(
            string: text,
            attributes: [
                .font: baseFont,
                .foregroundColor: palette.text,
                .paragraphStyle: paragraph,
            ]
        )

        var cursor = Utf16Cursor(text: text)

        for line in sourceLines {
            let lineStartByte = Int(line.start)
            let contentStartByte = Int(line.contentStart)
            let lineEndByte = Int(line.end)
            let lineSize = fontSize(forHeading: line.headingLevel, base: baseFontSize)
            let isHeading = line.headingLevel > 0

            let lineStartUtf16 = cursor.advance(toByte: lineStartByte)
            let contentStartUtf16 = cursor.advance(toByte: contentStartByte)
            var runCursor = cursor
            let lineEndUtf16 = cursor.advance(toByte: lineEndByte)
            let lineNsRange = NSRange(location: lineStartUtf16, length: max(0, lineEndUtf16 - lineStartUtf16))

            if line.dimmed, lineNsRange.length > 0 {
                result.addAttribute(
                    .foregroundColor,
                    value: palette.text.withAlphaComponent(palette.focusDimAlpha),
                    range: lineNsRange
                )
            }

            if contentStartByte > lineStartByte {
                let prefixNsRange = NSRange(
                    location: lineStartUtf16,
                    length: max(0, contentStartUtf16 - lineStartUtf16)
                )
                if prefixNsRange.length > 0 {
                    let prefixColor = line.dimmed
                        ? palette.marker.withAlphaComponent(palette.focusDimAlpha)
                        : palette.marker
                    result.addAttribute(.foregroundColor, value: prefixColor, range: prefixNsRange)
                    result.addAttribute(.font, value: monoFont(size: max(12, lineSize * 0.88)), range: prefixNsRange)
                }
            }

            if isHeading, lineNsRange.length > 0 {
                let headingParagraph = NSMutableParagraphStyle()
                headingParagraph.lineHeightMultiple = 1.25
                headingParagraph.paragraphSpacingBefore = line.headingLevel == 1 ? 8 : 6
                headingParagraph.paragraphSpacing = 4
                result.addAttribute(.paragraphStyle, value: headingParagraph, range: lineNsRange)
            }

            var byteCursor = contentStartByte
            for run in line.runs {
                let runLen = Int(run.len)
                guard runLen > 0, byteCursor < lineEndByte else { continue }
                let runEnd = min(byteCursor + runLen, lineEndByte)
                let runStartUtf16 = runCursor.advance(toByte: byteCursor)
                let runEndUtf16 = runCursor.advance(toByte: runEnd)
                byteCursor = runEnd

                let nsRange = NSRange(location: runStartUtf16, length: max(0, runEndUtf16 - runStartUtf16))
                guard nsRange.length > 0 else { continue }

                let styles = run.styles
                let isBold = isHeading || styles.contains(.strong)
                let isItalic = styles.contains(.emphasis)
                let isMarker = styles.contains(.marker)
                let isCode = styles.contains(.code) || styles.contains(.math)

                let runFont: UIFont
                if isCode {
                    runFont = monoFont(size: max(12, lineSize * 0.88))
                } else if isMarker && !line.caretOnLine {
                    runFont = proseFont(size: max(11, lineSize * 0.82), bold: false, italic: false)
                } else {
                    runFont = proseFont(size: lineSize, bold: isBold, italic: isItalic)
                }
                result.addAttribute(.font, value: runFont, range: nsRange)

                var fg = palette.text
                if isMarker {
                    fg = palette.marker
                } else if styles.contains(.link) {
                    fg = palette.link
                } else if styles.contains(.taskDone) {
                    fg = palette.marker
                }

                if line.dimmed {
                    fg = fg.withAlphaComponent(palette.focusDimAlpha)
                }
                result.addAttribute(.foregroundColor, value: fg, range: nsRange)

                if isCode {
                    result.addAttribute(.backgroundColor, value: palette.codeBackground, range: nsRange)
                }
                if styles.contains(.highlight) {
                    result.addAttribute(.backgroundColor, value: palette.highlightBackground, range: nsRange)
                }
                if styles.contains(.strikethrough) || styles.contains(.taskDone) {
                    result.addAttribute(.strikethroughStyle, value: NSUnderlineStyle.single.rawValue, range: nsRange)
                }
                if styles.contains(.link) && !isMarker {
                    result.addAttribute(.underlineStyle, value: NSUnderlineStyle.single.rawValue, range: nsRange)
                }
            }
        }

        return result
    }

    private static func fontSize(forHeading level: UInt8, base: CGFloat) -> CGFloat {
        switch level {
        case 1: return base * 1.65
        case 2: return base * 1.35
        case 3: return base * 1.18
        case 4: return base * 1.08
        default: return base
        }
    }

    private static func proseFont(size: CGFloat, bold: Bool, italic: Bool) -> UIFont {
        var traits: UIFontDescriptor.SymbolicTraits = []
        if bold { traits.insert(.traitBold) }
        if italic { traits.insert(.traitItalic) }
        let base = UIFont.systemFont(ofSize: size)
        if let desc = base.fontDescriptor.withSymbolicTraits(traits) {
            return UIFont(descriptor: desc, size: size)
        }
        return base
    }

    private static func monoFont(size: CGFloat) -> UIFont {
        UIFont.monospacedSystemFont(ofSize: size, weight: .regular)
    }
}
