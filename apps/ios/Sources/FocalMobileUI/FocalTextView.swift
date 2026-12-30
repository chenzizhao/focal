import SwiftUI
import FocalCore

#if canImport(UIKit)
import UIKit

/// Native iOS/iPadOS TextKit 2 editor view backed by `FocalEditorViewModel`.
public struct FocalTextView: UIViewRepresentable {
    @ObservedObject var viewModel: FocalEditorViewModel
    var isDark: Bool
    var baseFontSize: CGFloat

    public init(viewModel: FocalEditorViewModel, isDark: Bool, baseFontSize: CGFloat = 17) {
        self.viewModel = viewModel
        self.isDark = isDark
        self.baseFontSize = baseFontSize
    }

    public func makeCoordinator() -> Coordinator {
        Coordinator(viewModel: viewModel)
    }

    public func makeUIView(context: Context) -> UITextView {
        let textView = UITextView(usingTextLayoutManager: true)
        textView.delegate = context.coordinator
        textView.backgroundColor = .clear
        textView.textContainerInset = UIEdgeInsets(top: 24, left: 20, bottom: 120, right: 20)
        textView.alwaysBounceVertical = true
        textView.keyboardDismissMode = .interactive
        textView.smartQuotesType = .no
        textView.smartDashesType = .no
        applyStyling(to: textView, context: context)
        return textView
    }

    public func updateUIView(_ textView: UITextView, context: Context) {
        guard !context.coordinator.isApplying else { return }
        applyStyling(to: textView, context: context)
    }

    private func applyStyling(to textView: UITextView, context: Context) {
        // Never overwrite textStorage mid-IME composition (e.g., Pinyin/Japanese/autocorrect).
        guard textView.markedTextRange == nil else { return }

        context.coordinator.isApplying = true
        defer { context.coordinator.isApplying = false }

        let typewriter = viewModel.status.focusMode
        let visibleHeight = max(200, textView.bounds.height - textView.adjustedContentInset.top - textView.adjustedContentInset.bottom)
        let desiredTop: CGFloat = typewriter ? visibleHeight * 0.42 : 24
        let desiredBottom: CGFloat = typewriter ? visibleHeight * 0.55 : 120
        if abs(textView.textContainerInset.top - desiredTop) > 1
            || abs(textView.textContainerInset.bottom - desiredBottom) > 1
        {
            textView.textContainerInset = UIEdgeInsets(top: desiredTop, left: 20, bottom: desiredBottom, right: 20)
        }

        let styled = MarkdownStyler.attributedString(
            text: viewModel.text,
            sourceLines: viewModel.sourceLines,
            isDark: isDark,
            baseFontSize: baseFontSize
        )
        let storage = textView.textStorage
        storage.beginEditing()
        if storage.string != styled.string {
            storage.setAttributedString(styled)
        } else {
            let fullRange = NSRange(location: 0, length: storage.length)
            styled.enumerateAttributes(in: fullRange, options: []) { attrs, range, _ in
                storage.setAttributes(attrs, range: range)
            }
        }
        storage.endEditing()

        let selected = viewModel.selection
        let maxLen = storage.length
        let clamped = NSRange(
            location: min(selected.location, maxLen),
            length: min(selected.length, max(0, maxLen - min(selected.location, maxLen)))
        )
        if textView.selectedRange != clamped {
            textView.selectedRange = clamped
        }

        if typewriter {
            centerCaret(in: textView, animated: true)
        }
    }

    private func centerCaret(in textView: UITextView, animated: Bool) {
        guard let selectedRange = textView.selectedTextRange else { return }
        let caret = textView.caretRect(for: selectedRange.end)
        guard caret.origin.y.isFinite else { return }
        let visibleHeight = textView.bounds.height - textView.adjustedContentInset.top - textView.adjustedContentInset.bottom
        guard visibleHeight > 0 else { return }
        // Place the active line slightly above vertical center (42% down) so it
        // stays comfortably above the keyboard and floating bar.
        let targetY = caret.midY - visibleHeight * 0.42
        let minOffset = -textView.adjustedContentInset.top
        let maxOffset = max(minOffset, textView.contentSize.height - textView.bounds.height + textView.adjustedContentInset.bottom)
        let clampedY = max(minOffset, min(targetY, maxOffset))
        if abs(textView.contentOffset.y - clampedY) > 2 {
            textView.setContentOffset(CGPoint(x: textView.contentOffset.x, y: clampedY), animated: animated)
        }
    }

    public final class Coordinator: NSObject, UITextViewDelegate {
        let viewModel: FocalEditorViewModel
        var isApplying = false

        init(viewModel: FocalEditorViewModel) {
            self.viewModel = viewModel
        }

        public func textView(
            _ textView: UITextView,
            shouldChangeTextIn range: NSRange,
            replacementText text: String
        ) -> Bool {
            guard !isApplying else { return true }
            if text == "\n" && range.length == 0 {
                Task { @MainActor in
                    viewModel.updateSelection(range)
                    viewModel.apply(.newline)
                }
                return false
            }
            Task { @MainActor in
                viewModel.replaceText(in: range, with: text)
            }
            return false
        }

        public func textViewDidChangeSelection(_ textView: UITextView) {
            guard !isApplying else { return }
            let range = textView.selectedRange
            Task { @MainActor in
                viewModel.updateSelection(range)
            }
        }

        public func scrollViewWillBeginDragging(_ scrollView: UIScrollView) {
            Task { @MainActor in
                viewModel.revealChrome()
            }
        }

        public func textViewDidEndEditing(_ textView: UITextView) {
            Task { @MainActor in
                viewModel.revealChrome()
            }
        }
    }
}

#elseif canImport(AppKit)
import AppKit

/// macOS TextKit 2 preview view using the exact same `FocalEditorViewModel`
/// and `MarkdownStyler` as iOS, so the MVP can be interacted with and tested
/// even before Xcode / iOS Simulator is installed.
public struct FocalTextView: NSViewRepresentable {
    @ObservedObject var viewModel: FocalEditorViewModel
    var isDark: Bool
    var baseFontSize: CGFloat

    public init(viewModel: FocalEditorViewModel, isDark: Bool, baseFontSize: CGFloat = 16) {
        self.viewModel = viewModel
        self.isDark = isDark
        self.baseFontSize = baseFontSize
    }

    public func makeCoordinator() -> Coordinator {
        Coordinator(viewModel: viewModel)
    }

    public func makeNSView(context: Context) -> NSScrollView {
        let scrollView = NSScrollView()
        scrollView.hasVerticalScroller = true
        scrollView.drawsBackground = false

        let textView = NSTextView()
        textView.delegate = context.coordinator
        textView.isRichText = true
        textView.drawsBackground = false
        textView.isAutomaticQuoteSubstitutionEnabled = false
        textView.isAutomaticDashSubstitutionEnabled = false
        textView.textContainerInset = NSSize(width: 24, height: 24)
        textView.isVerticallyResizable = true
        textView.isHorizontallyResizable = false
        textView.autoresizingMask = [.width]
        textView.textContainer?.widthTracksTextView = true

        scrollView.documentView = textView
        applyStyling(to: textView, context: context)
        return scrollView
    }

    public func updateNSView(_ scrollView: NSScrollView, context: Context) {
        guard !context.coordinator.isApplying,
              let textView = scrollView.documentView as? NSTextView
        else { return }
        applyStyling(to: textView, context: context)
    }

    private func applyStyling(to textView: NSTextView, context: Context) {
        context.coordinator.isApplying = true
        defer { context.coordinator.isApplying = false }

        let typewriter = viewModel.status.focusMode
        let viewportHeight = textView.enclosingScrollView?.contentView.bounds.height ?? 600
        let verticalInset: CGFloat = typewriter ? max(120, viewportHeight * 0.42) : 24
        let desiredInset = NSSize(width: 24, height: verticalInset)
        if abs(textView.textContainerInset.height - desiredInset.height) > 1 {
            textView.textContainerInset = desiredInset
        }

        let styled = MarkdownStyler.attributedString(
            text: viewModel.text,
            sourceLines: viewModel.sourceLines,
            isDark: isDark,
            baseFontSize: baseFontSize
        )
        textView.textStorage?.setAttributedString(styled)
        let maxLen = styled.length
        let loc = min(viewModel.selection.location, maxLen)
        let len = min(viewModel.selection.length, max(0, maxLen - loc))
        let clamped = NSRange(location: loc, length: len)
        if textView.selectedRange() != clamped {
            textView.setSelectedRange(clamped)
        }

        if typewriter {
            centerCaret(in: textView, selection: clamped)
        }
    }

    private func centerCaret(in textView: NSTextView, selection: NSRange) {
        guard let scrollView = textView.enclosingScrollView else { return }
        let clipView = scrollView.contentView
        let viewportHeight = clipView.bounds.height
        guard viewportHeight > 0 else {
            DispatchQueue.main.async {
                self.centerCaret(in: textView, selection: selection)
            }
            return
        }

        let safeLoc = min(selection.location, max(0, (textView.string as NSString).length))
        let caretY: CGFloat
        if let tlm = textView.textLayoutManager,
           let contentManager = tlm.textContentManager,
           let loc = contentManager.location(contentManager.documentRange.location, offsetBy: safeLoc)
        {
            tlm.ensureLayout(for: tlm.documentRange)
            var foundY: CGFloat?
            tlm.enumerateTextLayoutFragments(from: loc, options: [.ensuresLayout]) { fragment in
                foundY = fragment.layoutFragmentFrame.midY + textView.textContainerInset.height
                return false
            }
            guard let y = foundY else { return }
            caretY = y
        } else if let lm = textView.layoutManager, let container = textView.textContainer {
            lm.ensureLayout(for: container)
            let glyphRange = lm.glyphRange(forCharacterRange: NSRange(location: safeLoc, length: 0), actualCharacterRange: nil)
            caretY = lm.boundingRect(forGlyphRange: glyphRange, in: container).midY + textView.textContainerInset.height
        } else {
            return
        }

        textView.sizeToFit()
        let targetY = max(0, caretY - viewportHeight * 0.42)
        let maxY = max(0, textView.bounds.height - viewportHeight)
        let clampedY = min(targetY, maxY)
        if abs(clipView.bounds.origin.y - clampedY) > 2 {
            clipView.scroll(to: NSPoint(x: 0, y: clampedY))
            scrollView.reflectScrolledClipView(clipView)
        }
    }

    public final class Coordinator: NSObject, NSTextViewDelegate {
        let viewModel: FocalEditorViewModel
        var isApplying = false

        init(viewModel: FocalEditorViewModel) {
            self.viewModel = viewModel
        }

        public func textView(
            _ textView: NSTextView,
            shouldChangeTextIn affectedCharRange: NSRange,
            replacementString: String?
        ) -> Bool {
            guard !isApplying, let replacement = replacementString else { return true }
            if replacement == "\n" && affectedCharRange.length == 0 {
                Task { @MainActor in
                    viewModel.updateSelection(affectedCharRange)
                    viewModel.apply(.newline)
                }
                return false
            }
            Task { @MainActor in
                viewModel.replaceText(in: affectedCharRange, with: replacement)
            }
            return false
        }

        public func textViewDidChangeSelection(_ notification: Notification) {
            guard !isApplying,
                  let textView = notification.object as? NSTextView
            else { return }
            let range = textView.selectedRange()
            Task { @MainActor in
                viewModel.updateSelection(range)
            }
        }
    }
}
#endif
