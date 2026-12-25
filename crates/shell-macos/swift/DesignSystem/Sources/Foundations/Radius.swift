// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// Corner radii. Capsules (half the height) are written as `Capsule()`, not a number.
public enum Radius {
    /// Small buttons.
    public static let button: CGFloat = 6
    /// Rows, inputs, selection.
    public static let row: CGFloat = 8
    /// Panels, popovers and cards on a surface.
    public static let panel: CGFloat = 10
    /// Glass panels that float over content: suggestions, confirmation bars. With the standard
    /// inset of 8, the rows inside come out at the row radius.
    public static let floating: CGFloat = 16
    /// Large glass panels: the command palette.
    public static let floatingLarge: CGFloat = 22

    static let all: [(String, CGFloat)] = [
        ("button", button), ("row", row), ("panel", panel),
        ("floating", floating), ("floatingLarge", floatingLarge),
    ]
}

extension Shape where Self == RoundedRectangle {
    /// A continuous rounded rectangle at a radius step.
    public static func rounded(_ radius: CGFloat) -> RoundedRectangle {
        RoundedRectangle(cornerRadius: radius, style: .continuous)
    }
}
