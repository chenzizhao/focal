import SwiftUI
import UniformTypeIdentifiers
import FocalCore

public extension UTType {
    /// Markdown content type (`.md`), falling back to `.plainText`.
    static let focalMarkdown = UTType(filenameExtension: "md", conformingTo: .plainText) ?? .plainText
}

/// Byte-exact Markdown `FileDocument` for iOS/iPadOS `DocumentGroup`
/// (Files.app, iCloud Drive, Working Copy).
public struct FocalDocument: FileDocument {
    public static var readableContentTypes: [UTType] { [.focalMarkdown, .plainText] }

    public var rawBytes: Data

    public init(rawBytes: Data = Data()) {
        self.rawBytes = rawBytes
    }

    public init(configuration: ReadConfiguration) throws {
        self.rawBytes = configuration.file.regularFileContents ?? Data()
    }

    public func fileWrapper(configuration: WriteConfiguration) throws -> FileWrapper {
        FileWrapper(regularFileWithContents: rawBytes)
    }
}
