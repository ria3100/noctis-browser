// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// The window's glass and floating glass over a light, a dark and a saturated background, in both
/// themes.
struct GlassPage: View {
    let settings: GallerySettings
    let windowGlass: WindowGlassLook

    var body: some View {
        VStack(alignment: .leading, spacing: Spacing.section) {
            note("Glass is for the window's frame, one piece behind everything in the window, and for parts that float over content. It is never on content and never on other glass.")
            section("The window's glass", note: "Regular glass without a color of its own; only Increase Contrast puts a layer of the window color under it. The text on it keeps its contrast by its own color. Here the background is inside the gallery's window; behind a real window the system blurs the desktop and other windows, so colors and blur differ a little. The glass follows the gallery's window: click another window to see it inactive, as exported images show it. The gallery's Increase Contrast does not reach the system's own colors, so secondary text in dark looks whiter with it than it does with the system's setting.")
            samples { WindowGlassSample(look: windowGlass, backdrop: $0) }
            section("Floating glass", note: "Control glass is plain and reacts to the pointer; reading glass carries the window color so its text stays readable.")
            samples { backdrop in
                GlassSample()
                    .padding(Spacing.large)
                    .frame(maxWidth: .infinity)
                    .background { backdrop.view }
                    .clipped()
            }
        }
    }

    private func note(_ text: String) -> some View {
        Text(text)
            .textRole(.caption)
            .foregroundStyle(ColorRole.secondaryText)
            .fixedSize(horizontal: false, vertical: true)
            .padding(.horizontal, Spacing.large)
    }

    private func section(_ title: String, note: String) -> some View {
        GallerySection(title, note: note) { EmptyView() }
            .padding(.horizontal, Spacing.large)
    }

    /// `sample` over each background, in light and dark.
    private func samples(@ViewBuilder _ sample: @escaping (GlassBackdrop) -> some View) -> some View {
        ForEach(GlassBackdrop.allCases, id: \.self) { backdrop in
            VStack(alignment: .leading, spacing: Spacing.standard) {
                Text(backdrop.name)
                    .textRole(.body, weight: .semibold)
                    .foregroundStyle(ColorRole.text)
                    .padding(.horizontal, Spacing.large)
                settings.lightAndDark {
                    ForEach([false, true], id: \.self) { dark in
                        AppearanceScope(dark: dark, settings: settings) { sample(backdrop) }
                    }
                }
            }
        }
    }
}

private struct GlassSample: View {
    @Environment(\.colorSchemeContrast) private var contrast
    var body: some View {
        VStack(alignment: .leading, spacing: Spacing.medium) {
            HStack(spacing: Spacing.medium) {
                HStack(spacing: Spacing.standard) {
                    Image(systemName: "magnifyingglass")
                        .font(TextRole.caption.font(.medium))
                        .foregroundStyle(ColorRole.secondaryText)
                    Text("example.com/glass")
                        .textRole(.body)
                        .foregroundStyle(ColorRole.text)
                    Spacer(minLength: 0)
                }
                .padding(.horizontal, Spacing.medium)
                .frame(width: 220, height: Sizing.floatingBar)
                .floatingGlass(.control, in: Capsule())
                Image(systemName: "text.magnifyingglass")
                    .font(TextRole.body.font(.medium))
                    .foregroundStyle(ColorRole.text)
                    .frame(width: Sizing.floatingBar, height: Sizing.floatingBar)
                    .floatingGlass(.control, in: Circle())
            }
            VStack(alignment: .leading, spacing: 0) {
                Text("Search or enter address")
                    .textRole(.body)
                    .foregroundStyle(Color(nsColor: ColorRole.placeholder(increasedContrast: contrast == .increased)))
                    .padding(.horizontal, Spacing.standard)
                    .frame(height: Sizing.row)
                ListRow("Liquid - Reference", symbol: "clock", detail: "example.org/liquid", label: "Liquid - Reference, example.org/liquid") {}
                ListRow("Glass - Reference", symbol: "clock", detail: "example.org/glass", label: "Glass - Reference, example.org/glass", isSelected: true) {}
            }
            .padding(Spacing.standard)
            .frame(width: 300)
            .containerShape(.rounded(Radius.floating))
            .floatingGlass(.reading, in: .rounded(Radius.floating))
            HStack(spacing: Spacing.medium) {
                VStack(alignment: .leading, spacing: Spacing.tight) {
                    Text("Allow example.com to use your camera?")
                        .textRole(.body, weight: .semibold)
                        .foregroundStyle(ColorRole.text)
                    Text("A request that needs a decision.")
                        .textRole(.caption)
                        .foregroundStyle(ColorRole.secondaryText)
                }
                Spacer(minLength: 0)
                Button("Don't Allow") {}.buttonStyle(.normal)
                Button("Allow") {}.buttonStyle(.primary)
            }
            .padding(Spacing.medium)
            .frame(width: 460)
            .floatingGlass(.reading, in: .rounded(Radius.floating))
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}
