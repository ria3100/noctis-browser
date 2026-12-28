// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// A page to open with one click, shown as a square icon with the title under it, for a grid of
/// shortcuts. The icon is an image (a site's icon), else the first letter of the title. Without an
/// image and with `symbol`, it shows the symbol (an "add" tile).
public struct Tile: View {
    let title: String
    let image: Image?
    let symbol: String?
    let tooltip: String?
    let action: () -> Void

    /// - Parameter tooltip: Shown under the pointer in place of the title (a shortcut's URL).
    public init(_ title: String, image: Image? = nil, symbol: String? = nil, tooltip: String? = nil, action: @escaping () -> Void) {
        self.title = title
        self.image = image
        self.symbol = symbol
        self.tooltip = tooltip
        self.action = action
    }

    public var body: some View {
        Button(action: action) {
            VStack(spacing: Spacing.standard) {
                icon
                    .frame(width: Sizing.tileIcon, height: Sizing.tileIcon)
                    .surface(.card, in: .rounded(Radius.panel))
                Text(title)
                    .textRole(.caption, weight: .medium)
                    .foregroundStyle(ColorRole.text)
                    .multilineTextAlignment(.center)
                    // Two lines' room under every tile, so a row of them lines up.
                    .lineLimit(2, reservesSpace: true)
                    .truncationMode(.tail)
            }
            .padding(.vertical, Spacing.medium)
            .padding(.horizontal, Spacing.standard)
            .frame(width: Sizing.tile)
            .help(tooltip ?? title)
        }
        .buttonStyle(TileButtonStyle())
        .accessibilityLabel(title)
    }

    @ViewBuilder private var icon: some View {
        if let image {
            image.resizable().scaledToFit().padding(Spacing.medium)
        } else if let symbol {
            Image(systemName: symbol)
                .font(TextRole.heading.font())
                .foregroundStyle(ColorRole.secondaryText)
        } else {
            Text(title.prefix(1).uppercased())
                .textRole(.title, weight: .semibold)
                .foregroundStyle(ColorRole.secondaryText)
        }
    }
}

private struct TileButtonStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        TileBody(configuration: configuration)
    }
}

private struct TileBody: View {
    let configuration: ButtonStyleConfiguration
    @State private var hovered = false
    @Environment(\.isEnabled) private var enabled
    @Environment(\.isFocused) private var focused
    @Environment(\.forcedInteraction) private var forced
    @Environment(\.selectedFillHasEdge) private var hasEdge

    var body: some View {
        let state = InteractionState(hovered: hovered, pressed: configuration.isPressed, focused: focused, enabled: enabled, forced: forced)
        let shape = RoundedRectangle.rounded(Radius.panel)
        configuration.label
            .background {
                ZStack {
                    if state.pressed { shape.fill(Fill.selected).selectedEdge(in: shape) }
                    if state.hovered, !(state.pressed && hasEdge) { shape.fill(Fill.hover) }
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
