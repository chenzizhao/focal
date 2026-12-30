import SwiftUI
import UniformTypeIdentifiers
import FocalCore

/// Byte-exact Markdown `FileDocument` for iOS/iPadOS `DocumentGroup`
/// (Files.app, iCloud Drive, Working Copy).
public struct FocalDocument: FileDocument {
    public static var readableContentTypes: [UTType] { [.plainText] }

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
