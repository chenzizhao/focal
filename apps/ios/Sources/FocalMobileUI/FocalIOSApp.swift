import SwiftUI
import FocalCore

#if os(iOS)
/// iOS/iPadOS `DocumentGroup` entry point (Files.app, iCloud Drive, Working Copy).
public struct FocalDocumentEditorView: View {
    @Binding var document: FocalDocument
    @StateObject private var viewModel: FocalEditorViewModel
    @Environment(\.colorScheme) private var colorScheme

    public init(document: Binding<FocalDocument>) {
        self._document = document
        self._viewModel = StateObject(wrappedValue: FocalEditorViewModel(bytes: document.wrappedValue.rawBytes))
    }

    public var body: some View {
        FocalEditorScreen(
            viewModel: viewModel,
            isDark: colorScheme == .dark,
            baseFontSize: 17
        )
        .onChange(of: viewModel.revision) { _ in
            document.rawBytes = viewModel.encodeForSave()
        }
    }
}
#endif
