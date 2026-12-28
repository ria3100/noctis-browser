// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import AppKit
import SwiftUI

/// The values of an app's window glass (see "The window's glass" in DESIGN.md). The app owns them
/// and gives them to the gallery, so the sample shows what its windows do.
public struct WindowGlassLook: Equatable, Sendable {
    /// How much of the window color is where, as alpha.
    public struct State: Equatable, Sendable {
        /// On the glass.
        let layer: Double
        let increasedContrastLayer: Double
        /// On the glass, under a panel of content.
        let panel: Double

        public init(layer: Double, increasedContrastLayer: Double, panel: Double) {
            self.layer = layer
            self.increasedContrastLayer = increasedContrastLayer
            self.panel = panel
        }
    }

    public struct Theme: Equatable, Sendable {
        let active: State
        let inactive: State
        /// The frame with Reduce Transparency, as white.
        let opaqueWhite: Double

        public init(active: State, inactive: State, opaqueWhite: Double) {
            self.active = active
            self.inactive = inactive
            self.opaqueWhite = opaqueWhite
        }
    }

    let light: Theme
    let dark: Theme

    public init(light: Theme, dark: Theme) {
        self.light = light
        self.dark = dark
    }
}

/// A small window over `backdrop`: a frame with text, symbols, a selected row and a search field
/// on its one piece of glass, and a page and a panel of content that rest on it.
struct WindowGlassSample: View {
    let look: WindowGlassLook
    let backdrop: GlassBackdrop
    @State private var query = ""
    @Environment(\.colorScheme) private var scheme
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    @Environment(\.galleryWindowIsActive) private var active

    private static let sidebarWidth: CGFloat = 184
    private static let contentHeight: CGFloat = 208

    private var theme: WindowGlassLook.Theme { scheme == .dark ? look.dark : look.light }
    private var state: WindowGlassLook.State { active ? theme.active : theme.inactive }

    var body: some View {
        VStack(alignment: .leading, spacing: Spacing.standard) {
            toolbar
            HStack(alignment: .top, spacing: Spacing.standard) {
                sidebar.frame(width: Self.sidebarWidth)
                content("Page", detail: "Opaque").surface(.page, in: .rounded(Radius.panel))
                content("Panel", detail: "The window color on the glass")
                    .background(ColorRole.window.opacity(reduceTransparency ? 1 : state.panel), in: .rounded(Radius.panel))
            }
            .frame(height: Self.contentHeight)
        }
        .padding(Spacing.standard)
        .background { frame }
        .clipShape(.rounded(Radius.floating))
        .padding(Spacing.large)
        .background { backdrop.view }
        .clipped()
    }

    @ViewBuilder private var frame: some View {
        if reduceTransparency {
            Color(white: theme.opaqueWhite)
        } else {
            ZStack {
                FrostedGlass()
                ColorRole.window.opacity(contrast == .increased ? state.increasedContrastLayer : state.layer)
            }
        }
    }

    private var toolbar: some View {
        HStack(spacing: Spacing.medium) {
            ForEach(["sidebar.left", "chevron.left", "chevron.right", "arrow.clockwise"], id: \.self) { symbol in
                Image(systemName: symbol)
                    .font(TextRole.body.font())
                    .foregroundStyle(ColorRole.secondaryText)
            }
        }
        .padding(.horizontal, Spacing.standard)
        .frame(height: Sizing.toolbarButton)
    }

    private var sidebar: some View {
        VStack(alignment: .leading, spacing: 0) {
            SearchField("Search", text: $query, clearLabel: "Clear", placeholder: "Search")
                .onWindowGlass()
                .padding(.bottom, Spacing.standard)
            Text("Secondary text")
                .textRole(.body)
                .foregroundStyle(ColorRole.secondaryTextOnGlass)
                .materialInk()
                .padding(.horizontal, Spacing.standard)
                .frame(height: Sizing.row)
            row("Text", symbol: "globe")
            row("Selected row", symbol: "globe", selected: true)
        }
    }

    private func row(_ title: String, symbol: String, selected: Bool = false) -> some View {
        HStack(spacing: Spacing.standard) {
            Image(systemName: symbol)
                .foregroundStyle(ColorRole.secondaryTextOnGlass)
                .materialInk()
                .frame(width: Sizing.icon)
            Text(title)
                .textRole(.listRow)
                .foregroundStyle(ColorRole.text)
                .materialInk()
        }
        .padding(.horizontal, Spacing.standard)
        .frame(maxWidth: .infinity, minHeight: Sizing.row, alignment: .leading)
        .background {
            if selected { RoundedRectangle.rounded(Radius.row).fill(Fill.selected).selectedEdge(in: RoundedRectangle.rounded(Radius.row)) }
        }
    }

    private func content(_ title: String, detail: String) -> some View {
        VStack(alignment: .leading, spacing: Spacing.tight) {
            Text(title)
                .textRole(.heading, weight: .semibold)
                .foregroundStyle(ColorRole.text)
            Text(detail)
                .textRole(.caption)
                .foregroundStyle(ColorRole.secondaryText)
        }
        .padding(Spacing.medium)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }
}

/// The material of a window's frame. It blends within the gallery's window, since the sample's
/// background is in there too.
private struct FrostedGlass: NSViewRepresentable {
    func makeNSView(context: Context) -> NSVisualEffectView {
        let glass = NSVisualEffectView()
        glass.material = .fullScreenUI
        glass.blendingMode = .withinWindow
        glass.state = .active
        return glass
    }

    func updateNSView(_ glass: NSVisualEffectView, context: Context) {}
}
