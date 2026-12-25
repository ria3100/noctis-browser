// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// Opaque or faint surfaces that are part of the window, as opposed to glass that floats over
/// content.
public enum SurfaceRole: Sendable {
    /// The window's own frame: sidebar, toolbar.
    case window
    /// Content: forms, documents.
    case page
    /// A card of rows on a page: the card fill and a border.
    case card
    /// A field at rest: the hover fill and a border.
    case field
}

private struct SurfaceModifier<S: Shape>: ViewModifier {
    let role: SurfaceRole
    let shape: S

    func body(content: Content) -> some View {
        switch role {
        case .window:
            content.background(ColorRole.window, in: shape)
        case .page:
            content.background(ColorRole.page, in: shape)
        case .card:
            content
                .background(Fill.card, in: shape)
                .overlay { shape.stroke(Fill.border, lineWidth: 1).allowsHitTesting(false) }
        case .field:
            content
                .background(Fill.hover, in: shape)
                .overlay { shape.stroke(Fill.border, lineWidth: 1).allowsHitTesting(false) }
        }
    }
}

extension View {
    /// Puts the view on a surface of the window (not glass).
    public func surface(_ role: SurfaceRole, in shape: some Shape) -> some View {
        modifier(SurfaceModifier(role: role, shape: shape))
    }
}
