// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import CoreGraphics

/// Gaps and padding. The closer two things are related, the narrower the gap.
public enum Spacing {
    /// A label and its description; buttons in a cluster.
    public static let tight: CGFloat = 2
    /// A small mark and its owner.
    public static let small: CGFloat = 4
    /// An icon and its text; controls; rows.
    public static let standard: CGFloat = 8
    /// Padding of panels and form rows.
    public static let medium: CGFloat = 12
    /// Groups, window margins, indents.
    public static let large: CGFloat = 16
    /// Sections.
    public static let section: CGFloat = 24

    /// Where text starts in a form: the page title, section headings and the text of rows, measured
    /// from the edge of the cards.
    public static let formInset: CGFloat = large

    static let all: [(String, CGFloat)] = [
        ("tight", tight), ("small", small), ("standard", standard),
        ("medium", medium), ("large", large), ("section", section),
    ]
}
