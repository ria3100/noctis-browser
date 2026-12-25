// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// The states every part shows, each visible without color.
enum Interaction: CaseIterable, Sendable {
    case normal, hovered, pressed, focused, disabled

    var name: String {
        switch self {
        case .normal: "Normal"
        case .hovered: "Hover"
        case .pressed: "Pressed"
        case .focused: "Focus"
        case .disabled: "Disabled"
        }
    }
}

extension EnvironmentValues {
    /// Shows a part in a fixed state, for the gallery (pointer and focus states cannot be produced
    /// there otherwise).
    @Entry var forcedInteraction: Interaction?
    /// Whether rows fill under the pointer. Off where a second fill would hide which row Return
    /// acts on.
    @Entry public var rowHover = true
}

/// What a part looks like right now: the real pointer, press and focus, or the forced state.
struct InteractionState {
    var hovered: Bool
    var pressed: Bool
    var focused: Bool
    var enabled: Bool

    init(hovered: Bool, pressed: Bool, focused: Bool, enabled: Bool, forced: Interaction?) {
        self.hovered = (hovered || forced == .hovered) && enabled
        self.pressed = (pressed || forced == .pressed) && enabled
        self.focused = focused || forced == .focused
        self.enabled = enabled && forced != .disabled
        if !self.enabled {
            self.hovered = false
            self.pressed = false
        }
    }
}

/// The keyboard focus ring around a shape: the system's focus color, outside the shape.
struct FocusRing<S: Shape>: ViewModifier {
    let shape: S
    let visible: Bool

    func body(content: Content) -> some View {
        content.overlay {
            if visible {
                shape
                    .stroke(ColorRole.focusRing, lineWidth: Sizing.focusRing)
                    .padding(-Sizing.focusRing / 2)
                    .allowsHitTesting(false)
            }
        }
    }
}

extension View {
    func focusRing(_ visible: Bool, in shape: some Shape) -> some View {
        modifier(FocusRing(shape: shape, visible: visible))
    }

    /// The disabled look: the whole part at 40% opacity.
    func disabledLook(_ enabled: Bool) -> some View {
        opacity(enabled ? 1 : Sizing.disabledOpacity)
    }
}
