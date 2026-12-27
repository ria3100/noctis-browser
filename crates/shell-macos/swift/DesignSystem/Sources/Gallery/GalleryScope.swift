// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import AppKit
import SwiftUI

/// The accessibility settings the gallery shows its parts with, instead of the system's.
struct GallerySettings: Equatable, Sendable {
    var increaseContrast = false
    var reduceTransparency = false
    var reduceMotion = false
    /// On screen, pages wrap what is wider than their column; exported images keep every row whole.
    var wraps = false
    /// Light goes above dark where there is no room for them side by side.
    var stacks = false

    /// The narrowest page that shows light and dark side by side.
    private static let sideBySideWidth: CGFloat = 1200

    func fitted(to width: CGFloat) -> GallerySettings {
        var fitted = self
        fitted.wraps = true
        fitted.stacks = width < Self.sideBySideWidth
        return fitted
    }

    var lightAndDark: AnyLayout {
        stacks ? AnyLayout(VStackLayout(spacing: 0)) : AnyLayout(HStackLayout(alignment: .top, spacing: 0))
    }

    var suffix: String {
        var parts: [String] = []
        if increaseContrast { parts.append("contrast") }
        if reduceTransparency { parts.append("opaque") }
        if reduceMotion { parts.append("still") }
        return parts.isEmpty ? "" : "-" + parts.joined(separator: "-")
    }
}

extension View {
    func gallerySettings(_ settings: GallerySettings) -> some View {
        environment(\._colorSchemeContrast, settings.increaseContrast ? .increased : .standard)
            .environment(\._accessibilityReduceTransparency, settings.reduceTransparency)
            .environment(\._accessibilityReduceMotion, settings.reduceMotion)
            // Parts look as in the key window, even when the gallery is behind other windows.
            .environment(\.controlActiveState, .key)
            .environment(\.galleryWraps, settings.wraps)
    }
}

extension EnvironmentValues {
    /// Set for the gallery on screen; see `GallerySettings.wraps`.
    @Entry var galleryWraps = false
}

nonisolated extension EnvironmentValues {
    /// Whether the gallery's window is active, which `gallerySettings` hides from the parts.
    @Entry var galleryWindowIsActive = false
}

private struct WindowActivityReader: ViewModifier {
    @Environment(\.appearsActive) private var active

    func body(content: Content) -> some View {
        content.environment(\.galleryWindowIsActive, active)
    }
}

/// Shows its content in a fixed appearance. The content runs in its own hosting view with that
/// NSAppearance, so AppKit-based parts (fields) and glass follow it as well as SwiftUI colors.
struct AppearanceScope<Content: View>: NSViewControllerRepresentable {
    let dark: Bool
    let settings: GallerySettings
    let content: Content

    init(dark: Bool, settings: GallerySettings, @ViewBuilder content: () -> Content) {
        self.dark = dark
        self.settings = settings
        self.content = content()
    }

    private var root: some View {
        content
            .gallerySettings(settings)
            .environment(\.colorScheme, dark ? .dark : .light)
            .modifier(WindowActivityReader())
    }

    func makeNSViewController(context: Context) -> NSHostingController<AnyView> {
        let controller = NSHostingController(rootView: AnyView(root))
        controller.sizingOptions = [.intrinsicContentSize]
        controller.view.appearance = NSAppearance(named: dark ? .darkAqua : .aqua)
        return controller
    }

    func updateNSViewController(_ controller: NSHostingController<AnyView>, context: Context) {
        controller.rootView = AnyView(root)
        controller.view.appearance = NSAppearance(named: dark ? .darkAqua : .aqua)
    }

    func sizeThatFits(_ proposal: ProposedViewSize, nsViewController controller: NSHostingController<AnyView>, context: Context) -> CGSize? {
        let width = proposal.width ?? 600
        let size = controller.sizeThatFits(in: CGSize(width: width, height: .greatestFiniteMagnitude))
        return CGSize(width: width, height: size.height)
    }
}

/// The same content in light and dark, side by side, on the window surface.
struct LightAndDark<Content: View>: View {
    let settings: GallerySettings
    let content: () -> Content

    init(_ settings: GallerySettings, @ViewBuilder content: @escaping () -> Content) {
        self.settings = settings
        self.content = content
    }

    var body: some View {
        settings.lightAndDark {
            ForEach([false, true], id: \.self) { dark in
                AppearanceScope(dark: dark, settings: settings) {
                    VStack(alignment: .leading, spacing: Spacing.medium) {
                        Text(dark ? "Dark" : "Light")
                            .textRole(.caption, weight: .semibold)
                            .foregroundStyle(ColorRole.secondaryText)
                        content()
                    }
                    .padding(Spacing.large)
                    .frame(maxWidth: .infinity, alignment: .topLeading)
                    .background(ColorRole.window)
                }
            }
        }
    }
}

/// A grid of one part in every state: a label column, then one column per state.
struct StateGrid<Part: View>: View {
    let states: [Interaction]
    let rows: [(String, () -> Part)]

    init(states: [Interaction] = Interaction.allCases, rows: [(String, () -> Part)]) {
        self.states = states
        self.rows = rows
    }

    private static var labelWidth: CGFloat { 96 }
    @Environment(\.galleryWraps) private var wraps

    var body: some View {
        if wraps {
            // Where the states do not fit side by side, they go on further lines.
            ViewThatFits(in: .horizontal) {
                grid(states)
                grids(of: 3)
                grids(of: 2)
                grids(of: 1)
            }
        } else {
            grid(states)
        }
    }

    private func grids(of count: Int) -> some View {
        VStack(alignment: .leading, spacing: Spacing.large) {
            ForEach(Array(stride(from: 0, to: states.count, by: count)), id: \.self) { start in
                grid(Array(states[start..<min(start + count, states.count)]))
            }
        }
    }

    private func grid(_ states: [Interaction]) -> some View {
        Grid(alignment: .leading, horizontalSpacing: Spacing.standard, verticalSpacing: Spacing.medium) {
            GridRow {
                Color.clear.frame(width: Self.labelWidth, height: 1)
                ForEach(states, id: \.self) { state in
                    Text(state.name)
                        .textRole(.caption)
                        .foregroundStyle(ColorRole.secondaryText)
                }
            }
            ForEach(rows.indices, id: \.self) { index in
                GridRow {
                    Text(rows[index].0)
                        .textRole(.caption)
                        .foregroundStyle(ColorRole.secondaryText)
                        .frame(width: Self.labelWidth, alignment: .leading)
                    ForEach(states, id: \.self) { state in
                        rows[index].1()
                            .environment(\.forcedInteraction, state)
                            .disabled(state == .disabled)
                    }
                }
            }
        }
    }
}

/// A row of samples; on screen, what does not fit goes on further lines.
struct SampleRow<Content: View>: View {
    let alignment: VerticalAlignment
    let spacing: CGFloat
    let content: Content
    @Environment(\.galleryWraps) private var wraps

    init(alignment: VerticalAlignment = .center, spacing: CGFloat, @ViewBuilder content: () -> Content) {
        self.alignment = alignment
        self.spacing = spacing
        self.content = content()
    }

    var body: some View {
        let layout = wraps
            ? AnyLayout(WrappingLayout(spacing: spacing, bottom: alignment == .bottom))
            : AnyLayout(HStackLayout(alignment: alignment, spacing: spacing))
        layout { content }
    }
}

/// Views in lines from the leading edge, each line as tall as its tallest view.
private struct WrappingLayout: Layout {
    let spacing: CGFloat
    let bottom: Bool

    private func lines(_ width: CGFloat, _ sizes: [CGSize]) -> [Range<Int>] {
        var lines: [Range<Int>] = []
        var start = 0
        var x: CGFloat = 0
        for (index, size) in sizes.enumerated() {
            if index > start && x + size.width > width {
                lines.append(start..<index)
                start = index
                x = 0
            }
            x += size.width + spacing
        }
        if start < sizes.count { lines.append(start..<sizes.count) }
        return lines
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let sizes = subviews.map { $0.sizeThatFits(.unspecified) }
        var total = CGSize.zero
        for line in lines(proposal.width ?? .infinity, sizes) {
            let width = sizes[line].reduce(-spacing) { $0 + $1.width + spacing }
            total.width = max(total.width, width)
            total.height += (sizes[line].map(\.height).max() ?? 0) + (total.height == 0 ? 0 : spacing)
        }
        return total
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let sizes = subviews.map { $0.sizeThatFits(.unspecified) }
        var y = bounds.minY
        for line in lines(bounds.width, sizes) {
            let height = sizes[line].map(\.height).max() ?? 0
            var x = bounds.minX
            for index in line {
                let offset = (height - sizes[index].height) * (bottom ? 1 : 0.5)
                subviews[index].place(at: CGPoint(x: x, y: y + offset), proposal: .unspecified)
                x += sizes[index].width + spacing
            }
            y += height + spacing
        }
    }
}

/// A titled block on a gallery page.
struct GallerySection<Content: View>: View {
    let title: String
    let note: String?
    let content: Content

    init(_ title: String, note: String? = nil, @ViewBuilder content: () -> Content) {
        self.title = title
        self.note = note
        self.content = content()
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Spacing.standard) {
            Text(title)
                .textRole(.body, weight: .semibold)
                .foregroundStyle(ColorRole.text)
            if let note {
                Text(note)
                    .textRole(.caption)
                    .foregroundStyle(ColorRole.secondaryText)
                    .fixedSize(horizontal: false, vertical: true)
            }
            content
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// Backgrounds glass is checked over: a light page, a dark page and a saturated one.
enum GlassBackdrop: CaseIterable, Sendable {
    case light, dark, vivid

    var name: String {
        switch self {
        case .light: "Light page"
        case .dark: "Dark page"
        case .vivid: "Saturated page"
        }
    }

    @ViewBuilder
    var view: some View {
        switch self {
        case .light:
            ZStack(alignment: .topLeading) {
                Color.white
                SampleText(color: .black.opacity(0.8))
            }
        case .dark:
            ZStack(alignment: .topLeading) {
                Color(white: 0.08)
                SampleText(color: .white.opacity(0.85))
            }
        case .vivid:
            LinearGradient(
                colors: [.red, .orange, .yellow, .green, .cyan, .blue, .purple, .pink],
                startPoint: .topLeading,
                endPoint: .bottomTrailing
            )
        }
    }
}

/// Lines of page text under the glass, so the samples show how text behind it blurs.
private struct SampleText: View {
    let color: Color

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            ForEach(0..<14, id: \.self) { line in
                Text(line % 4 == 0 ? "A heading on the page below" : "Body text of the page that runs under the floating part, line \(line).")
                    .font(.system(size: line % 4 == 0 ? 18 : 13, weight: line % 4 == 0 ? .bold : .regular))
                    .foregroundStyle(color)
            }
        }
        .padding(Spacing.large)
    }
}

/// Shows a screen as with Increase Contrast, Reduce Transparency or Reduce Motion on, without
/// changing the system's settings, for screenshots of a running app.
public struct AccessibilityPreview: Sendable {
    let settings: GallerySettings
    /// As with VoiceOver or Full Keyboard Access on: controls that show on hover always show.
    let showsAllControls: Bool

    /// Reads a comma-separated list of `contrast`, `opaque`, `still` and `voiceover`; nil when
    /// empty.
    public init?(_ list: String?) {
        let parts = Set((list ?? "").split(separator: ",").map { $0.trimmingCharacters(in: .whitespaces) })
        guard !parts.isEmpty else { return nil }
        settings = GallerySettings(
            increaseContrast: parts.contains("contrast"),
            reduceTransparency: parts.contains("opaque"),
            reduceMotion: parts.contains("still")
        )
        showsAllControls = parts.contains("voiceover")
    }
}

extension View {
    /// Applies `preview` when there is one.
    @ViewBuilder public func accessibilityPreview(_ preview: AccessibilityPreview?) -> some View {
        if let preview {
            environment(\._colorSchemeContrast, preview.settings.increaseContrast ? .increased : .standard)
                .environment(\._accessibilityReduceTransparency, preview.settings.reduceTransparency)
                .environment(\._accessibilityReduceMotion, preview.settings.reduceMotion)
                .environment(\.showsAllControls, preview.showsAllControls)
        } else {
            self
        }
    }
}

extension EnvironmentValues {
    /// Set by `accessibilityPreview` to show controls as VoiceOver or Full Keyboard Access would.
    @Entry var showsAllControls = false
}
