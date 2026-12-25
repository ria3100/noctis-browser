// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// What a piece of floating glass is for, which decides how much of the content below may show
/// through it.
public enum GlassRole: Sendable {
    /// A control that is acted on, not read: a bar while it is edited, a round button. Plain glass,
    /// which reacts to the pointer.
    case control
    /// A part whose text is read or which asks for a decision: suggestions, a palette, a
    /// confirmation bar. The glass carries a layer of the window color, so text keeps its contrast
    /// over any page.
    case reading
}

/// How strong the window color is under a reading part's text, by theme: the weakest layer that
/// keeps body text above 7:1 and secondary text near the system color's own contrast over light,
/// dark and saturated pages (measured; see DESIGN.md). Dark glass picks up more of the page's
/// color, so it needs more.
enum ReadingBacking {
    static func opacity(dark: Bool, increasedContrast: Bool) -> Double {
        let base = dark ? 0.8 : 0.6
        return increasedContrast ? min(base + 0.2, 1) : base
    }
}

nonisolated extension EnvironmentValues {
    /// Whether the view is on reading glass.
    @Entry var onReadingGlass = false
}

/// The color of secondary text. On reading glass it is stronger than the system's secondary
/// color: what shows through the glass would take that one below 4.5:1.
nonisolated public struct ReadableSecondary: ShapeStyle {
    public func resolve(in environment: EnvironmentValues) -> Color {
        guard environment.onReadingGlass else { return Color(nsColor: .secondaryLabelColor) }
        return environment.colorScheme == .dark ? .white.opacity(0.78) : .black.opacity(0.65)
    }
}

extension ShapeStyle where Self == ReadableSecondary {
    public nonisolated static var readableSecondary: ReadableSecondary { ReadableSecondary() }
}

private struct FloatingGlassModifier<S: Shape>: ViewModifier {
    let role: GlassRole
    let shape: S
    let isActive: Bool
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.colorScheme) private var scheme

    func body(content: Content) -> some View {
        let increased = contrast == .increased
        content
            .environment(\.onReadingGlass, role == .reading && isActive)
            .glassEffect(glass, in: shape)
            // Behind the glass, not on it: a small piece of glass otherwise turns light or dark
            // with the page below, whatever the theme.
            .background {
                if isActive {
                    if reduceTransparency {
                        shape.fill(ColorRole.window)
                    } else if role == .reading {
                        shape.fill(ColorRole.window.opacity(ReadingBacking.opacity(dark: scheme == .dark, increasedContrast: increased)))
                    }
                }
            }
            .overlay {
                // Glass has no edge of its own against a similar page: in light that is most
                // pages, and in dark a reading part's layer matches a dark one. Increase
                // Contrast and Reduce Transparency draw it on every part.
                if isActive, increased || reduceTransparency || scheme == .light || role == .reading {
                    shape.stroke(Fill.border, lineWidth: 1).allowsHitTesting(false)
                }
            }
    }

    private var glass: Glass {
        guard isActive, !reduceTransparency else { return .identity }
        return role == .control ? .regular.interactive() : .regular
    }
}

extension View {
    /// Floats the view on glass. Use it only for controls that float over content, never for
    /// content or list rows, and never on top of other glass. With Reduce Transparency the glass
    /// becomes the opaque window surface with a border.
    ///
    /// Give shapes that turn into each other the same `glassEffectID` in one
    /// `GlassEffectContainer` (see DESIGN.md for which parts share a container).
    ///
    /// - Parameter isActive: False keeps the glass identity in place without drawing it, so a part
    ///   can rest on a surface and become glass when it floats.
    public func floatingGlass(_ role: GlassRole, in shape: some Shape, isActive: Bool = true) -> some View {
        modifier(FloatingGlassModifier(role: role, shape: shape, isActive: isActive))
    }
}
