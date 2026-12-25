// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import AppKit
import SwiftUI

/// The default height: room for a few lines.
private let textAreaHeight: CGFloat = 96

/// A wrapping field for longer text: Return starts a new line and Tab moves to the next field.
/// The window holding it decides what ⌘Return does (see `TextAreaField`).
public struct TextArea: View {
    let label: String
    @Binding var text: String
    let placeholder: String
    @State private var focused = false
    @Environment(\.isEnabled) private var enabled

    /// - Parameters:
    ///   - label: What VoiceOver reads; the visible label is the form row's.
    ///   - placeholder: Describes the content, not an instruction.
    public init(_ label: String, text: Binding<String>, placeholder: String = "") {
        self.label = label
        _text = text
        self.placeholder = placeholder
    }

    public var body: some View {
        let shape = RoundedRectangle.rounded(Radius.row)
        WrappingInput(text: $text, label: label, placeholder: placeholder, onFocusChange: { focused = $0 })
            .padding(Spacing.standard)
            .frame(height: textAreaHeight)
            .surface(.field, in: shape)
            .focusRing(focused, in: shape)
            .disabledLook(enabled)
    }
}

/// The AppKit field of a `TextArea`, which the field editor's delegate is while it is typed in.
public final class TextAreaField: NSTextField {
    var onFocus: () -> Void = {}

    override public func becomeFirstResponder() -> Bool {
        let became = super.becomeFirstResponder()
        if became { onFocus() }
        return became
    }
}

private struct WrappingInput: NSViewRepresentable {
    @Binding var text: String
    let label: String
    let placeholder: String
    let onFocusChange: (Bool) -> Void
    @Environment(\.colorSchemeContrast) private var contrast

    func makeNSView(context: Context) -> TextAreaField {
        let field = TextAreaField()
        field.isBordered = false
        field.drawsBackground = false
        field.focusRingType = .none
        field.isEditable = true
        field.usesSingleLineMode = false
        field.lineBreakMode = .byWordWrapping
        field.maximumNumberOfLines = 0
        field.cell?.wraps = true
        field.cell?.isScrollable = false
        field.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        field.setContentCompressionResistancePriority(.defaultLow, for: .vertical)
        field.delegate = context.coordinator
        field.onFocus = { context.coordinator.parent.onFocusChange(true) }
        field.font = TextRole.body.nsFont()
        field.setAccessibilityLabel(label)
        field.stringValue = text
        return field
    }

    func updateNSView(_ field: TextAreaField, context: Context) {
        context.coordinator.parent = self
        field.placeholderAttributedString = NSAttributedString(
            string: placeholder,
            attributes: [
                .foregroundColor: ColorRole.placeholder(increasedContrast: contrast == .increased),
                .font: TextRole.body.nsFont(),
            ]
        )
        // The text is left alone while an input method is composing, so the marked text survives.
        let composing = (field.currentEditor() as? NSTextView)?.hasMarkedText() ?? false
        if !composing, field.stringValue != text {
            field.stringValue = text
        }
    }

    func sizeThatFits(_ proposal: ProposedViewSize, nsView _: TextAreaField, context _: Context) -> CGSize? {
        proposal.replacingUnspecifiedDimensions()
    }

    func makeCoordinator() -> Coordinator { Coordinator(parent: self) }

    final class Coordinator: NSObject, NSTextFieldDelegate {
        var parent: WrappingInput

        init(parent: WrappingInput) { self.parent = parent }

        func controlTextDidChange(_ notification: Notification) {
            guard let field = notification.object as? NSTextField else { return }
            parent.text = field.stringValue
        }

        func controlTextDidEndEditing(_: Notification) {
            parent.onFocusChange(false)
        }

        func control(_: NSControl, textView: NSTextView, doCommandBy selector: Selector) -> Bool {
            guard selector == #selector(NSResponder.insertNewline(_:)) else { return false }
            textView.insertNewlineIgnoringFieldEditor(nil)
            return true
        }
    }
}
