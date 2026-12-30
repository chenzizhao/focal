import SwiftUI
import FocalMobileUI

@main
struct FocalApp: App {
    var body: some Scene {
        DocumentGroup(newDocument: FocalDocument(rawBytes: Data(focalSampleDocument.utf8))) { file in
            FocalDocumentEditorView(document: file.$document)
        }
    }
}
