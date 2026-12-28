// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// Text buttons: `Button("Save") { … }.buttonStyle(.primary)`. The size follows
/// `.controlSize(.large)` (32 tall) or the standard 24. Built on the system button, so Return
/// presses the default button, Esc the cancel button, Space the focused one, and VoiceOver reads
/// the title.
public struct TextButtonStyle: ButtonStyle {
    public enum Kind: CaseIterable, Sendable {
        /// The one action a screen leads to; at most one per screen.
        case primary
        /// Every other action.
        case normal
        /// Deleting or removing.
        case destructive
    }

    let kind: Kind

    public init(_ kind: Kind) { self.kind = kind }

    public func makeBody(configuration: Configuration) -> some View {
        TextButtonBody(kind: kind, configuration: configuration)
    }
}

extension ButtonStyle where Self == TextButtonStyle {
    public static var primary: TextButtonStyle { TextButtonStyle(.primary) }
    public static var normal: TextButtonStyle { TextButtonStyle(.normal) }
    public static var destructive: TextButtonStyle { TextButtonStyle(.destructive) }
}

private struct TextButtonBody: View {
    let kind: TextButtonStyle.Kind
    let configuration: ButtonStyleConfiguration
    @State private var hovered = false
    @Environment(\.isEnabled) private var enabled
    @Environment(\.isFocused) private var focused
    @Environment(\.controlSize) private var size
    @Environment(\.forcedInteraction) private var forced

    var body: some View {
        let state = InteractionState(hovered: hovered, pressed: configuration.isPressed, focused: focused, enabled: enabled, forced: forced)
        let large = size == .large || size == .extraLarge
        let shape = RoundedRectangle.rounded(Radius.button)
        configuration.label
            .textRole(.body, weight: kind == .primary ? .semibold : .regular)
            .lineLimit(1)
            .foregroundStyle(foreground)
            .padding(.horizontal, Sizing.buttonPadding)
            .frame(minHeight: large ? Sizing.controlLarge : Sizing.control)
            .background { background(state).clipShape(shape) }
            .selectedEdge(in: shape, isShown: kind != .primary && (state.hovered || state.pressed))
            .contentShape(shape)
            .opacity(state.pressed ? Sizing.pressedOpacity : 1)
            .focusRing(state.focused, in: shape)
            .disabledLook(state.enabled)
            .onHover { hovered = $0 }
            .animation(.hover, value: state.hovered)
            .animation(.press, value: state.pressed)
            .focusEffectDisabled()
    }

    private var foreground: Color {
        switch kind {
        case .primary: ColorRole.page
        case .normal: ColorRole.text
        case .destructive: ColorRole.danger
        }
    }

    @ViewBuilder
    private func background(_ state: InteractionState) -> some View {
        switch kind {
        case .primary:
            // Lightens under the pointer: the text color over a little of the page color.
            ZStack {
                ColorRole.text
                ColorRole.page.opacity(state.hovered && !state.pressed ? 0.15 : 0)
            }
        case .normal, .destructive:
            Rectangle().fill(state.hovered || state.pressed ? Fill.selected : Fill.hover)
        }
    }
}

/// Image-only buttons: a symbol without a border, the hover fill under the pointer, the selected
/// fill while pressed or while on.
struct IconButtonStyle: ButtonStyle {
    let isOn: Bool
    let side: CGFloat

    func makeBody(configuration: Configuration) -> some View {
        IconButtonBody(isOn: isOn, side: side, configuration: configuration)
    }
}

private struct IconButtonBody: View {
    let isOn: Bool
    let side: CGFloat
    let configuration: ButtonStyleConfiguration
    @State private var hovered = false
    @Environment(\.isEnabled) private var enabled
    @Environment(\.isFocused) private var focused
    @Environment(\.forcedInteraction) private var forced

    var body: some View {
        let state = InteractionState(hovered: hovered, pressed: configuration.isPressed, focused: focused, enabled: enabled, forced: forced)
        let shape = RoundedRectangle.rounded(Radius.button)
        configuration.label
            .symbolVariant(isOn ? .fill : .none)
            .foregroundStyle(state.hovered || state.pressed || isOn ? ColorRole.text : ColorRole.secondaryText)
            .frame(width: side, height: side)
            .background {
                if state.pressed || isOn {
                    shape.fill(Fill.selected).selectedEdge(in: shape)
                } else if state.hovered {
                    shape.fill(Fill.hover)
                }
            }
            .contentShape(shape)
            .focusRing(state.focused, in: shape)
            .disabledLook(state.enabled)
            .onHover { hovered = $0 }
            .animation(.hover, value: state.hovered)
            .animation(.press, value: state.pressed)
            .focusEffectDisabled()
    }
}

/// Clickable rows: clear at rest, the hover fill under the pointer, the selected fill when
/// selected or pressed, both together for a selected row under the pointer (not where the selected
/// fill has an edge). The text keeps the text color in every state.
public struct RowButtonStyle: ButtonStyle {
    let isSelected: Bool

    public init(isSelected: Bool = false) { self.isSelected = isSelected }

    public func makeBody(configuration: Configuration) -> some View {
        RowButtonBody(isSelected: isSelected, configuration: configuration)
    }
}

extension ButtonStyle where Self == RowButtonStyle {
    public static func row(selected: Bool = false) -> RowButtonStyle { RowButtonStyle(isSelected: selected) }
}

private struct RowButtonBody: View {
    let isSelected: Bool
    let configuration: ButtonStyleConfiguration
    @State private var hovered = false
    @Environment(\.isEnabled) private var enabled
    @Environment(\.isFocused) private var focused
    @Environment(\.forcedInteraction) private var forced
    @Environment(\.rowHover) private var rowHover
    @Environment(\.selectedFillHasEdge) private var hasEdge

    var body: some View {
        let state = InteractionState(hovered: hovered && rowHover, pressed: configuration.isPressed, focused: focused, enabled: enabled, forced: forced)
        // Concentric with the panel the row sits in; the row radius when it sits on no panel.
        let shape = ConcentricRectangle(corners: .concentric(minimum: .fixed(Radius.row)), isUniform: true)
        let selected = isSelected || state.pressed
        configuration.label
            .foregroundStyle(ColorRole.text)
            .frame(maxWidth: .infinity, minHeight: Sizing.row, alignment: .leading)
            .background {
                ZStack {
                    if selected { shape.fill(Fill.selected).selectedEdge(in: shape) }
                    if state.hovered, !(selected && hasEdge) { shape.fill(Fill.hover) }
                }
            }
            .contentShape(shape)
            .focusRing(state.focused, in: shape)
            .disabledLook(state.enabled)
            .onHover { hovered = $0 }
            .animation(.hover, value: state.hovered)
            .focusEffectDisabled()
    }
}
