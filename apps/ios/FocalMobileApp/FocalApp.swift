import SwiftUI
import UniformTypeIdentifiers
import FocalMobileUI

@main
struct FocalApp: App {
    var body: some Scene {
        WindowGroup {
            FocalRootView()
        }
    }
}

private struct FocalRootView: View {
    @StateObject private var viewModel = FocalEditorViewModel.sample()
    @Environment(\.colorScheme) private var colorScheme
    @State private var showingImporter = false
    @State private var showingExporter = false
    @State private var exportDocument = FocalDocument()
    @State private var documentTitle = "Welcome.md"

    var body: some View {
        NavigationStack {
            FocalEditorScreen(
                viewModel: viewModel,
                isDark: colorScheme == .dark,
                baseFontSize: 17
            )
            .navigationTitle(documentTitle)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar(viewModel.isChromeHidden ? .hidden : .visible, for: .navigationBar)
            .statusBarHidden(viewModel.isChromeHidden)
            .animation(.easeInOut(duration: 0.22), value: viewModel.isChromeHidden)
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    Button {
                        showingImporter = true
                    } label: {
                        Image(systemName: "folder")
                    }
                    .accessibilityLabel("Open Markdown File")
                }
                ToolbarItem(placement: .topBarTrailing) {
                    Button {
                        exportDocument = FocalDocument(rawBytes: viewModel.encodeForSave())
                        showingExporter = true
                    } label: {
                        Image(systemName: "square.and.arrow.up")
                    }
                    .accessibilityLabel("Export Markdown File")
                }
            }
            .fileImporter(
                isPresented: $showingImporter,
                allowedContentTypes: [.plainText]
            ) { result in
                guard case .success(let url) = result else { return }
                let scoped = url.startAccessingSecurityScopedResource()
                defer { if scoped { url.stopAccessingSecurityScopedResource() } }
                if let data = try? Data(contentsOf: url) {
                    let loaded = FocalEditorViewModel(bytes: data)
                    viewModel.replaceText(
                        in: NSRange(location: 0, length: (viewModel.text as NSString).length),
                        with: loaded.text
                    )
                    viewModel.markSaved()
                    documentTitle = url.lastPathComponent
                }
            }
            .fileExporter(
                isPresented: $showingExporter,
                document: exportDocument,
                contentType: .plainText,
                defaultFilename: documentTitle
            ) { result in
                if case .success = result {
                    viewModel.markSaved()
                }
            }
        }
    }
}
