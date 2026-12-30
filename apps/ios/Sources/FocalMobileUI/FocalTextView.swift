import SwiftUI
import UIKit
import FocalCore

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
