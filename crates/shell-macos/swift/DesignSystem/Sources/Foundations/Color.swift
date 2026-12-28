// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import AppKit
import SwiftUI

/// Colors by role. Each is a system semantic color, so it follows the theme, the accent color the
/// user chose and Increase Contrast. Everything that is not a role here is monochrome: the text
/// color and the fills.
public enum ColorRole {
    /// Body, titles, primary symbols, the selected row's text.
    public static let text = Color(nsColor: .labelColor)
    /// Descriptions, details, subdued symbols.
    public static let secondaryText = Color(nsColor: .secondaryLabelColor)
    /// `secondaryText` on the window's glass (the sidebar), drawn with `.materialInk()`: a little
    /// darker than the system color in light.
    public static let secondaryTextOnGlass = Color(nsColor: NSColor(name: nil) { appearance in
        appearance.bestMatch(from: [.aqua, .darkAqua, .accessibilityHighContrastAqua, .accessibilityHighContrastDarkAqua]) == .aqua
            ? .black.withAlphaComponent(0.55) : .secondaryLabelColor
    })
    /// Marks that can go unread (a field's clear button). Instructions use `secondaryText`,
    /// placeholders `placeholder(increasedContrast:)`.
    public static let tertiaryText = Color(nsColor: .tertiaryLabelColor)
    /// The color under glass, and windows without it.
    public static let window = Color(nsColor: .windowBackgroundColor)
    /// Content surfaces: forms, documents.
    public static let page = Color(nsColor: .textBackgroundColor)
    /// The knob of a switch: white in both themes, as the system's.
    public static let knob = Color(nsColor: .white)
    /// Only a switch that is on and notification dots.
    public static let accent = Color(nsColor: .controlAccentColor)
    /// The keyboard focus ring.
    public static let focusRing = Color(nsColor: .keyboardFocusIndicatorColor)
    /// Deleting, errors.
    public static let danger = Color(nsColor: .systemRed)
    /// Something that needs a look or a decision.
    public static let warning = Color(nsColor: .systemOrange)
    /// Done.
    public static let success = Color(nsColor: .systemGreen)

    /// A field's placeholder: the text color, light enough to tell from typed text yet readable,
    /// since it can say what the field does (which search engine searches). At least 4.5:1 on a
    /// field in both themes; darker with Increase Contrast, whose fields are lighter, and stronger
    /// in dark on the window's glass, which a light background behind the window makes lighter.
    public static func placeholder(increasedContrast: Bool, onWindowGlass: Bool = false) -> NSColor {
        let base = placeholderAlpha(increasedContrast: increasedContrast)
        return NSColor(name: nil) { appearance in
            let dark = appearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua
            let alpha = onWindowGlass && dark ? max(base, 0.8) : base
            var color = NSColor.labelColor
            appearance.performAsCurrentDrawingAppearance {
                color = NSColor.labelColor.usingColorSpace(.sRGB) ?? .labelColor
            }
            return color.withAlphaComponent(alpha)
        }
    }

    public nonisolated static func placeholderAlpha(increasedContrast: Bool) -> Double {
        increasedContrast ? 0.66 : 0.6
    }
}

nonisolated extension EnvironmentValues {
    /// Whether the view is on the window's glass.
    @Entry var onWindowGlass = false
}

extension View {
    /// For parts on the window's glass: their placeholders keep their contrast there.
    public func onWindowGlass() -> some View {
        environment(\.onWindowGlass, true)
    }
}

/// The fills: the text color at an alpha that depends on the theme, stronger with Increase Contrast.
/// Usable wherever a shape style is, e.g. `.background(Fill.hover, in: shape)`.
public enum Fill: ShapeStyle, CaseIterable, Sendable {
    /// The surface of a card.
    case card
    /// Under the pointer, and the faint fill of fields.
    case hover
    /// Selected, current or pressed; with `selectedEdge(in:)` around it.
    case selected
    /// Borders and separators.
    case border
    /// The track of a switch that is on. Strong enough to tell from off at a glance, but not so
    /// strong in dark that the light knob disappears into it.
    case on

    public nonisolated func alpha(dark: Bool, increasedContrast: Bool) -> Double {
        if self == .on {
            return increasedContrast ? (dark ? 0.65 : 1) : (dark ? 0.5 : 0.8)
        }
        // The strongest that keeps secondary text on it at 4.5:1 on the frame of a window.
        if self == .selected, dark, increasedContrast { return 0.22 }
        let base: Double = switch self {
        case .card: dark ? 0.045 : 0.025
        case .hover: dark ? 0.09 : 0.05
        case .selected: dark ? 0.18 : 0.10
        case .border: 0.14
        case .on: 0
        }
        return min(increasedContrast ? base * 2 : base, 1)
    }

    public nonisolated func resolve(in environment: EnvironmentValues) -> Color.Resolved {
        var color = Color.primary.resolve(in: environment)
        color.opacity = Float(alpha(
            dark: environment.colorScheme == .dark,
            increasedContrast: environment.colorSchemeContrast == .increased
        ))
        return color
    }

    /// Replaces the system's Increase Contrast for AppKit drawing (checks only).
    @MainActor public static var increasedContrastOverride: Bool?

    /// The fill for AppKit drawing, fixed to the given appearance (call at draw time).
    @MainActor public func nsColor(for appearance: NSAppearance) -> NSColor {
        let dark = appearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
        let contrast = Self.increasedContrastOverride ?? NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast
        return NSColor.labelColor.withAlphaComponent(alpha(dark: dark, increasedContrast: contrast))
    }
}

extension Fill {
    /// Display names for the gallery.
    var name: String {
        switch self {
        case .card: "Card"
        case .hover: "Hover"
        case .selected: "Selected"
        case .border: "Border"
        case .on: "On"
        }
    }
}
