import Foundation

/// Bitmask flags matching `focal_core::analysis::InlineStyle` and `FfiStyleRun.styleBits`.
public struct FocalInlineStyle: OptionSet, Sendable {
    public let rawValue: UInt32

    public init(rawValue: UInt32) {
        self.rawValue = rawValue
    }

    public static let strong = FocalInlineStyle(rawValue: 1 << 0)
    public static let emphasis = FocalInlineStyle(rawValue: 1 << 1)
    public static let strikethrough = FocalInlineStyle(rawValue: 1 << 2)
    public static let code = FocalInlineStyle(rawValue: 1 << 3)
    public static let link = FocalInlineStyle(rawValue: 1 << 4)
    public static let highlight = FocalInlineStyle(rawValue: 1 << 5)
    public static let math = FocalInlineStyle(rawValue: 1 << 6)
    public static let marker = FocalInlineStyle(rawValue: 1 << 7)
    public static let html = FocalInlineStyle(rawValue: 1 << 8)
    public static let footnote = FocalInlineStyle(rawValue: 1 << 9)
    public static let image = FocalInlineStyle(rawValue: 1 << 10)
    public static let taskDone = FocalInlineStyle(rawValue: 1 << 13)
    public static let alertTitle = FocalInlineStyle(rawValue: 1 << 14)
    public static let label = FocalInlineStyle(rawValue: 1 << 15)
    public static let misspelled = FocalInlineStyle(rawValue: 1 << 16)
    public static let tag = FocalInlineStyle(rawValue: 1 << 17)
    public static let grammar = FocalInlineStyle(rawValue: 1 << 18)
    public static let style = FocalInlineStyle(rawValue: 1 << 19)
    public static let adjective = FocalInlineStyle(rawValue: 1 << 20)
    public static let noun = FocalInlineStyle(rawValue: 1 << 21)
    public static let adverb = FocalInlineStyle(rawValue: 1 << 22)
    public static let verb = FocalInlineStyle(rawValue: 1 << 23)
    public static let conjunction = FocalInlineStyle(rawValue: 1 << 24)
    public static let noted = FocalInlineStyle(rawValue: 1 << 25)
}

public extension FfiStyleRun {
    var styles: FocalInlineStyle {
        FocalInlineStyle(rawValue: styleBits)
    }
}
