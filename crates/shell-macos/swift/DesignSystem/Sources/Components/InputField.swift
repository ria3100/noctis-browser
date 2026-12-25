// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// A text field: the field surface at radius 8, 28 tall, text inset 8. An error turns the border
/// red and shows the reason below in the caption size, with a symbol so it does not rest on color.
public struct InputField: View {
    let label: String
    @Binding var text: String
    let placeholder: String
    let secure: Bool
    let contentType: NSTextContentType?
    let error: String?
    let onSubmit: () -> Void
    let onEndEditing: () -> Void
    @State private var focused = false
    @Environment(\.isEnabled) private var enabled
    @Environment(\.forcedInteraction) private var forced

    /// - Parameters:
    ///   - label: What VoiceOver reads; the visible label is the form row's.
    ///   - placeholder: Describes the content, not an instruction.
    ///   - secure: Hides the text (passwords).
    ///   - contentType: What the system may fill in (a user name, a password).
    ///   - error: What to change, shown below the field.
    /// - Parameter onEndEditing: Called when the field loses focus, for fields that save then
    ///   (form fields) as well as on Return.
    public init(_ label: String, text: Binding<String>, placeholder: String = "", secure: Bool = false, contentType: NSTextContentType? = nil, error: String? = nil, onSubmit: @escaping () -> Void = {}, onEndEditing: @escaping () -> Void = {}) {
        self.label = label
        _text = text
        self.placeholder = placeholder
        self.secure = secure
        self.contentType = contentType
        self.error = error
        self.onSubmit = onSubmit
        self.onEndEditing = onEndEditing
    }

    public var body: some View {
        let state = InteractionState(hovered: false, pressed: false, focused: focused, enabled: enabled, forced: forced)
        let shape = RoundedRectangle.rounded(Radius.row)
        VStack(alignment: .leading, spacing: Spacing.small) {
            TextInput(
                text: $text,
                label: label,
                placeholder: placeholder,
                secure: secure,
                contentType: contentType,
                onCommand: { selector in
                    guard selector == #selector(NSResponder.insertNewline(_:)) else { return false }
                    onSubmit()
                    return true
                },
                onFocusChange: { isFocused in
                    focused = isFocused
                    if !isFocused { onEndEditing() }
                }
            )
            .padding(.horizontal, Spacing.standard)
            .frame(height: Sizing.field)
            .surface(.field, in: shape)
            .overlay {
                if error != nil {
                    shape.stroke(ColorRole.danger, lineWidth: 1.5).allowsHitTesting(false)
                }
            }
            .focusRing(state.focused, in: shape)
            if let error {
                Label(error, systemImage: "exclamationmark.circle")
                    .textRole(.caption)
                    .foregroundStyle(ColorRole.danger)
                    .accessibilityLabel(error)
            }
        }
        .disabledLook(state.enabled)
        .disabled(!state.enabled)
    }
}
