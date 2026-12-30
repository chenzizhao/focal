import SwiftUI
import FocalCore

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
        .toolbar(viewModel.isChromeHidden ? .hidden : .visible, for: .navigationBar)
        .statusBarHidden(viewModel.isChromeHidden)
        .animation(.easeInOut(duration: 0.22), value: viewModel.isChromeHidden)
        .onChange(of: viewModel.revision) { _ in
            document.rawBytes = viewModel.encodeForSave()
        }
    }
}
