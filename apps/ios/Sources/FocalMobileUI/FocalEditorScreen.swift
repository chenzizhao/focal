import SwiftUI
import FocalCore

/// Minimal, iA Writer / Focal-inspired Markdown editor screen shared across
/// iPhone, iPad, and the macOS preview shell.
public struct FocalEditorScreen: View {
    @ObservedObject var viewModel: FocalEditorViewModel
    var isDark: Bool
    var baseFontSize: CGFloat

    public init(
        viewModel: FocalEditorViewModel,
        isDark: Bool = false,
        baseFontSize: CGFloat = 17
    ) {
        self.viewModel = viewModel
        self.isDark = isDark
        self.baseFontSize = baseFontSize
    }

    private var surfaceColor: Color {
        isDark
            ? Color(red: 0.11, green: 0.11, blue: 0.12)
            : Color(red: 0.99, green: 0.99, blue: 0.985)
    }

    private var barSurface: Color {
        isDark
            ? Color(red: 0.16, green: 0.16, blue: 0.18)
            : Color(red: 0.95, green: 0.95, blue: 0.96)
    }

    private var primaryText: Color {
        isDark ? Color(white: 0.92) : Color(white: 0.13)
    }

    private var mutedText: Color {
        isDark ? Color(white: 0.56) : Color(white: 0.45)
    }

    public var body: some View {
        ZStack(alignment: .top) {
            FocalTextView(
                viewModel: viewModel,
                isDark: isDark,
                baseFontSize: baseFontSize
            )
            .frame(maxWidth: 720)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(surfaceColor.ignoresSafeArea())

            // iA Writer–style top tap zone: tapping near the top while chrome is
            // hidden smoothly restores the navigation & formatting bars.
            if viewModel.isChromeHidden {
                VStack(spacing: 0) {
                    Capsule()
                        .fill(mutedText.opacity(0.28))
                        .frame(width: 34, height: 4)
                        .padding(.top, 8)
                    Spacer()
                }
                .frame(maxWidth: .infinity)
                .frame(height: 52)
                .contentShape(Rectangle())
                .onTapGesture {
                    withAnimation(.easeInOut(duration: 0.22)) {
                        viewModel.revealChrome()
                    }
                }
                .transition(.opacity)
            }

            // Hidden ⌘D shortcut matching Focal macOS & iA Writer so hardware
            // keyboards can toggle Focus Mode even while chrome is hidden.
            Button("") {
                viewModel.apply(.toggleFocusMode)
            }
            .keyboardShortcut("d", modifiers: .command)
            .opacity(0)
            .frame(width: 0, height: 0)
            .accessibilityHidden(true)
        }
        .safeAreaInset(edge: .bottom, spacing: 0) {
            if !viewModel.isChromeHidden {
                bottomBar
                    .padding(.horizontal, 12)
                    .padding(.vertical, 10)
                    .transition(.move(edge: .bottom).combined(with: .opacity))
            } else {
                // Quiet bottom grabber above the keyboard to bring chrome back.
                VStack {
                    Capsule()
                        .fill(mutedText.opacity(0.25))
                        .frame(width: 34, height: 4)
                }
                .frame(maxWidth: .infinity)
                .frame(height: 28)
                .contentShape(Rectangle())
                .onTapGesture {
                    withAnimation(.easeInOut(duration: 0.22)) {
                        viewModel.revealChrome()
                    }
                }
                .transition(.opacity)
            }
        }
        .animation(.easeInOut(duration: 0.22), value: viewModel.isChromeHidden)
        .preferredColorScheme(isDark ? .dark : .light)
    }

    private var bottomBar: some View {
        HStack(spacing: 4) {
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 4) {
                    toolbarButton("B", active: viewModel.status.isBold) {
                        viewModel.apply(.bold)
                    }
                    toolbarButton("I", active: viewModel.status.isItalic, italic: true) {
                        viewModel.apply(.italic)
                    }
                    toolbarButton("H", active: viewModel.status.heading > 0) {
                        let next: UInt8 = viewModel.status.heading >= 3 ? 0 : viewModel.status.heading + 1
                        viewModel.apply(.setHeading(level: next))
                    }
                    toolbarButton("•", active: false) {
                        viewModel.apply(.toggleBullets)
                    }
                    toolbarButton("☑", active: false) {
                        viewModel.apply(.toggleTask)
                    }
                    toolbarButton("`", active: viewModel.status.isCode) {
                        viewModel.apply(.inlineCode)
                    }
                    toolbarButton("⌘K", active: false) {
                        viewModel.apply(.insertLink)
                    }
                    Divider().frame(height: 16).padding(.horizontal, 2)
                    toolbarButton("Focus", active: viewModel.status.focusMode) {
                        viewModel.apply(.toggleFocusMode)
                    }
                    toolbarButton("↶", active: false) {
                        viewModel.apply(.undo)
                    }
                    toolbarButton("↷", active: false) {
                        viewModel.apply(.redo)
                    }
                }
            }

            Spacer(minLength: 6)

            HStack(spacing: 6) {
                if viewModel.status.isDirty {
                    Circle()
                        .fill(Color.accentColor)
                        .frame(width: 6, height: 6)
                }
                Text("\(viewModel.status.words)w · \(viewModel.status.minutes)m")
                    .font(.system(size: 11, weight: .medium, design: .monospaced))
                    .foregroundStyle(mutedText)
            }
            .padding(.trailing, 4)
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 7)
        .background(
            RoundedRectangle(cornerRadius: 12, style: .continuous)
                .fill(barSurface)
                .shadow(color: .black.opacity(isDark ? 0.35 : 0.1), radius: 8, y: 2)
        )
        .frame(maxWidth: 680)
    }

    private func toolbarButton(
        _ label: String,
        active: Bool,
        italic: Bool = false,
        action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            Text(label)
                .font(.system(size: 13, weight: active ? .bold : .medium))
                .italic(italic)
                .foregroundStyle(active ? Color.accentColor : primaryText)
                .padding(.horizontal, 8)
                .padding(.vertical, 5)
                .background(
                    RoundedRectangle(cornerRadius: 7, style: .continuous)
                        .fill(active ? Color.accentColor.opacity(0.16) : Color.clear)
                )
        }
        .buttonStyle(.plain)
    }
}
