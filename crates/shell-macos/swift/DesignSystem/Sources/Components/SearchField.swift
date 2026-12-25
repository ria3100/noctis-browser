// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// A search field: a capsule with the field surface, the magnifier on the left and a clear button
/// on the right. The standard size searches as the text changes; the large size (48 tall, heading
/// text) is for a screen built around one search and searches on Return.
public struct SearchField: View {
    public enum Size: CaseIterable, Sendable {
        case standard, large
    }

    let label: String
    @Binding var text: String
    let clearLabel: String
    let placeholder: String
    let size: Size
    let onSubmit: () -> Void
    let onCommand: (Selector) -> Bool
    let onMake: (NSTextField) -> Void
    @State private var focused = false
    @Environment(\.isEnabled) private var enabled
    @Environment(\.forcedInteraction) private var forced

    /// - Parameters:
    ///   - clearLabel: The clear button's tooltip and VoiceOver name, in the app's language.
    ///   - onCommand: Sees keys first (arrows to move through results, Esc on an empty field);
    ///     returns whether it handled them.
    ///   - onMake: Gets the AppKit field once it exists, to focus it.
    public init(
        _ label: String,
        text: Binding<String>,
        clearLabel: String,
        placeholder: String = "",
        size: Size = .standard,
        onSubmit: @escaping () -> Void = {},
        onCommand: @escaping (Selector) -> Bool = { _ in false },
        onMake: @escaping (NSTextField) -> Void = { _ in }
    ) {
        self.label = label
        _text = text
        self.clearLabel = clearLabel
        self.placeholder = placeholder
        self.size = size
        self.onSubmit = onSubmit
        self.onCommand = onCommand
        self.onMake = onMake
    }

    public var body: some View {
        let state = InteractionState(hovered: false, pressed: false, focused: focused, enabled: enabled, forced: forced)
        let large = size == .large
        HStack(spacing: large ? Spacing.medium : Spacing.small) {
            Image(systemName: "magnifyingglass")
                .font(large ? TextRole.heading.font(.medium) : TextRole.caption.font(.medium))
                .foregroundStyle(ColorRole.secondaryText)
                .accessibilityHidden(true)
            TextInput(
                text: $text,
                label: label,
                placeholder: placeholder,
                role: large ? .heading : .body,
                onCommand: { selector in
                    if onCommand(selector) { return true }
                    switch selector {
                    case #selector(NSResponder.insertNewline(_:)):
                        onSubmit()
                        return true
                    case #selector(NSResponder.cancelOperation(_:)) where !text.isEmpty:
                        text = ""
                        return true
                    default:
                        return false
                    }
                },
                onFocusChange: { focused = $0 },
                onMake: onMake
            )
            if !text.isEmpty {
                Button { text = "" } label: {
                    Image(systemName: "xmark.circle.fill")
                        .font(large ? TextRole.heading.font() : TextRole.body.font())
                        .foregroundStyle(ColorRole.tertiaryText)
                }
                .buttonStyle(.plain)
                .help(clearLabel)
                .accessibilityLabel(clearLabel)
            }
        }
        .padding(.horizontal, large ? Spacing.large : Spacing.standard + Spacing.tight)
        .frame(height: large ? Sizing.fieldLarge : Sizing.field)
        .surface(.field, in: Capsule())
        .focusRing(state.focused, in: Capsule())
        .disabledLook(state.enabled)
        .disabled(!state.enabled)
    }
}
