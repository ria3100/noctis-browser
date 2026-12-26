// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import AppKit
import SwiftUI

/// A single-line AppKit text field for SwiftUI, the base of the fields here. The system field
/// editor stays in charge, so input methods, undo and services work as in any field; Return, Esc
/// and the arrow keys reach `onCommand` only when no text is being composed.
public struct TextInput: NSViewRepresentable {
    @Binding var text: String
    let label: String
    let placeholder: String
    let role: TextRole
    let secure: Bool
    let contentType: NSTextContentType?
    let onCommand: (Selector) -> Bool
    let onFocusChange: (Bool) -> Void
    let onMake: (NSTextField) -> Void
    @Environment(\.isEnabled) private var enabled
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.onWindowGlass) private var onWindowGlass

    /// - Parameters:
    ///   - label: What VoiceOver reads for the field.
    ///   - secure: Hides the text (passwords).
    ///   - contentType: What the system may fill in (a user name, a password).
    ///   - onCommand: Gets key commands (`insertNewline:`, `cancelOperation:`, `moveUp:`…);
    ///     returns whether it handled them.
    ///   - onMake: Gets the AppKit field once made (to focus it from AppKit).
    public init(
        text: Binding<String>,
        label: String,
        placeholder: String = "",
        role: TextRole = .body,
        secure: Bool = false,
        contentType: NSTextContentType? = nil,
        onCommand: @escaping (Selector) -> Bool = { _ in false },
        onFocusChange: @escaping (Bool) -> Void = { _ in },
        onMake: @escaping (NSTextField) -> Void = { _ in }
    ) {
        _text = text
        self.label = label
        self.placeholder = placeholder
        self.role = role
        self.secure = secure
        self.contentType = contentType
        self.onCommand = onCommand
        self.onFocusChange = onFocusChange
        self.onMake = onMake
    }

    public func makeNSView(context: Context) -> NSTextField {
        let field: NSTextField & FocusReporting = secure ? FocusReportingSecureField() : FocusReportingField()
        field.isBordered = false
        field.drawsBackground = false
        field.focusRingType = .none
        field.lineBreakMode = .byTruncatingTail
        field.cell?.isScrollable = true
        field.cell?.wraps = false
        field.setContentHuggingPriority(.defaultLow, for: .horizontal)
        field.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        field.delegate = context.coordinator
        field.contentType = contentType
        field.onFocus = { context.coordinator.parent.onFocusChange(true) }
        apply(to: field, coordinator: context.coordinator)
        onMake(field)
        return field
    }

    public func updateNSView(_ field: NSTextField, context: Context) {
        context.coordinator.parent = self
        // A disabled NSTextField draws its value fainter than the placeholder; the field stays
        // enabled and stops taking input instead, and the container dims both alike.
        field.isEditable = enabled
        field.isSelectable = enabled
        field.setAccessibilityEnabled(enabled)
        if !enabled, field.currentEditor() != nil {
            field.window?.makeFirstResponder(nil)
        }
        apply(to: field, coordinator: context.coordinator)
        // The text is left alone while an input method is composing, so the marked text survives.
        let composing = (field.currentEditor() as? NSTextView)?.hasMarkedText() ?? false
        if !composing, field.stringValue != text {
            field.stringValue = text
        }
    }

    /// Sets the font, placeholder and label when they differ from what the field last got. A
    /// font change is skipped while text is being composed.
    private func apply(to field: NSTextField, coordinator: Coordinator) {
        let increased = contrast == .increased
        let appearance = Appearance(label: label, placeholder: placeholder, role: role, increasedContrast: increased)
        guard coordinator.appearance != appearance else { return }
        let composing = (field.currentEditor() as? NSTextView)?.hasMarkedText() ?? false
        if coordinator.appearance?.role != role, !composing {
            field.font = role.nsFont()
        }
        if coordinator.appearance?.placeholder != placeholder || coordinator.appearance?.role != role
            || coordinator.appearance?.increasedContrast != increased {
            field.placeholderAttributedString = NSAttributedString(
                string: placeholder,
                attributes: [.foregroundColor: ColorRole.placeholder(increasedContrast: increased, onWindowGlass: onWindowGlass), .font: role.nsFont()]
            )
        }
        if coordinator.appearance?.label != label {
            field.setAccessibilityLabel(label)
        }
        coordinator.appearance = composing && coordinator.appearance?.role != role
            ? Appearance(label: label, placeholder: placeholder, role: coordinator.appearance?.role ?? role, increasedContrast: increased)
            : appearance
    }

    struct Appearance: Equatable {
        var label: String
        var placeholder: String
        var role: TextRole
        var increasedContrast: Bool
    }

    public func makeCoordinator() -> Coordinator { Coordinator(parent: self) }

    public final class Coordinator: NSObject, NSTextFieldDelegate {
        var parent: TextInput
        /// What the field was last set up with.
        var appearance: Appearance?

        init(parent: TextInput) { self.parent = parent }

        public func controlTextDidChange(_ notification: Notification) {
            guard let field = notification.object as? NSTextField else { return }
            parent.text = field.stringValue
        }

        public func controlTextDidEndEditing(_ notification: Notification) {
            parent.onFocusChange(false)
        }

        public func control(_ control: NSControl, textView: NSTextView, doCommandBy selector: Selector) -> Bool {
            parent.onCommand(selector)
        }
    }
}

protocol FocusReporting: AnyObject {
    var onFocus: () -> Void { get set }
}

/// Reports when it takes the keyboard focus (the field editor takes over right after).
final class FocusReportingField: NSTextField, FocusReporting {
    var onFocus: () -> Void = {}

    override func becomeFirstResponder() -> Bool {
        let became = super.becomeFirstResponder()
        if became { onFocus() }
        return became
    }
}

/// A `FocusReportingField` that hides its text.
final class FocusReportingSecureField: NSSecureTextField, FocusReporting {
    var onFocus: () -> Void = {}

    override func becomeFirstResponder() -> Bool {
        let became = super.becomeFirstResponder()
        if became { onFocus() }
        return became
    }
}
