import Foundation
import SwiftUI
import FocalCore
import FocalMobileUI

#if os(macOS)
import AppKit

enum PreviewDevice: String, CaseIterable, Identifiable {
    case iPhone = "iPhone"
    case iPad = "iPad"

    var id: String { rawValue }
    var size: CGSize {
        switch self {
        case .iPhone: return CGSize(width: 393, height: 760)
        case .iPad: return CGSize(width: 820, height: 720)
        }
    }
}

@MainActor
final class PreviewSettings: ObservableObject {
    @Published var device: PreviewDevice = .iPhone
    @Published var isDark = false
}

struct PreviewChromeView: View {
    @StateObject private var viewModel = FocalEditorViewModel.sample()
    @StateObject private var settings = PreviewSettings()

    var body: some View {
        VStack(spacing: 12) {
            HStack(spacing: 12) {
                Picker("Device", selection: $settings.device) {
                    ForEach(PreviewDevice.allCases) { item in
                        Text(item.rawValue).tag(item)
                    }
                }
                .pickerStyle(.segmented)
                .frame(width: 180)

                Toggle("Dark", isOn: $settings.isDark)
                    .toggleStyle(.switch)

                Spacer()

                Text("FocalCore FFI · SwiftUI + TextKit 2")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            .padding(.horizontal, 16)
            .padding(.top, 12)

            FocalEditorScreen(
                viewModel: viewModel,
                isDark: settings.isDark,
                baseFontSize: settings.device == .iPhone ? 15.5 : 17
            )
            .frame(width: settings.device.size.width, height: settings.device.size.height)
            .clipShape(RoundedRectangle(cornerRadius: 24, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: 24, style: .continuous)
                    .stroke(Color.primary.opacity(0.15), lineWidth: 1)
            )
            .shadow(color: .black.opacity(0.18), radius: 18, y: 8)
            .padding(.horizontal, 20)
            .padding(.bottom, 20)
        }
    }
}

/// Renders a SwiftUI view containing `NSTextView` (AppKit-backed) to a PNG file
/// using an offscreen `NSWindow` + `bitmapImageRepForCachingDisplay`.
@MainActor
func renderSnapshot(
    view: some View,
    size: CGSize,
    outputURL: URL
) throws {
    let window = NSWindow(
        contentRect: NSRect(origin: .zero, size: size),
        styleMask: [.borderless],
        backing: .buffered,
        defer: false
    )
    window.appearance = NSAppearance(named: .aqua)
    let hosting = NSHostingView(rootView: view.frame(width: size.width, height: size.height))
    hosting.frame = NSRect(origin: .zero, size: size)
    window.contentView = hosting
    window.layoutIfNeeded()
    hosting.layoutSubtreeIfNeeded()
    // Let deferred initial layout & Typewriter centering settle.
    RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.08))
    hosting.layoutSubtreeIfNeeded()

    guard let rep = hosting.bitmapImageRepForCachingDisplay(in: hosting.bounds) else {
        throw NSError(domain: "FocalMobilePreview", code: 1, userInfo: [NSLocalizedDescriptionKey: "Could not allocate bitmap rep"])
    }
    hosting.cacheDisplay(in: hosting.bounds, to: rep)
    guard let png = rep.representation(using: .png, properties: [:]) else {
        throw NSError(domain: "FocalMobilePreview", code: 2, userInfo: [NSLocalizedDescriptionKey: "Could not encode PNG"])
    }
    try png.write(to: outputURL)
}

@MainActor
func runSnapshotMode(outputDir: String) throws {
    let dirURL = URL(fileURLWithPath: outputDir, isDirectory: true)
    try FileManager.default.createDirectory(at: dirURL, withIntermediateDirectories: true)

    // 1. iPhone Light
    let iphoneLightVM = FocalEditorViewModel.sample()
    try renderSnapshot(
        view: FocalEditorScreen(viewModel: iphoneLightVM, isDark: false, baseFontSize: 15.5)
            .clipShape(RoundedRectangle(cornerRadius: 24, style: .continuous)),
        size: PreviewDevice.iPhone.size,
        outputURL: dirURL.appendingPathComponent("focal-iphone-light.png")
    )

    // 2. iPhone Dark + Focus Mode (caret on the blockquote paragraph)
    let iphoneDarkVM = FocalEditorViewModel.sample()
    if let range = iphoneDarkVM.text.range(of: "Keep the editing brain") {
        let utf16Loc = iphoneDarkVM.text.utf16.distance(from: iphoneDarkVM.text.startIndex, to: range.lowerBound)
        iphoneDarkVM.updateSelection(NSRange(location: utf16Loc, length: 0))
    }
    iphoneDarkVM.apply(.toggleFocusMode)
    try renderSnapshot(
        view: FocalEditorScreen(viewModel: iphoneDarkVM, isDark: true, baseFontSize: 15.5)
            .clipShape(RoundedRectangle(cornerRadius: 24, style: .continuous)),
        size: PreviewDevice.iPhone.size,
        outputURL: dirURL.appendingPathComponent("focal-iphone-dark-focus.png")
    )

    // 3. iPad Light
    let ipadVM = FocalEditorViewModel.sample()
    try renderSnapshot(
        view: FocalEditorScreen(viewModel: ipadVM, isDark: false, baseFontSize: 17)
            .clipShape(RoundedRectangle(cornerRadius: 20, style: .continuous)),
        size: PreviewDevice.iPad.size,
        outputURL: dirURL.appendingPathComponent("focal-ipad-light.png")
    )

    print("Wrote 3 screenshots to \(dirURL.path)")
}

final class AppDelegate: NSObject, NSApplicationDelegate {
    var window: NSWindow?

    func applicationDidFinishLaunching(_ notification: Notification) {
        let args = CommandLine.arguments
        if let idx = args.firstIndex(of: "--snapshot"), idx + 1 < args.count {
            do {
                try runSnapshotMode(outputDir: args[idx + 1])
                NSApp.terminate(nil)
            } catch {
                fputs("Snapshot error: \(error)\n", stderr)
                exit(1)
            }
            return
        }

        let hosting = NSHostingController(rootView: PreviewChromeView())
        let win = NSWindow(contentViewController: hosting)
        win.title = "Focal Mobile MVP Preview"
        win.styleMask = [.titled, .closable, .miniaturizable, .resizable]
        win.center()
        win.makeKeyAndOrderFront(nil)
        self.window = win
        NSApp.activate(ignoringOtherApps: true)
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        true
    }
}

let app = NSApplication.shared
app.setActivationPolicy(.regular)
let delegate = AppDelegate()
app.delegate = delegate
app.run()
#endif
