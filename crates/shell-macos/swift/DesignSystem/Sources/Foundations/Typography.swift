// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// Text sizes by role. Set text apart by color first (text, secondary, tertiary), then by weight,
/// and only then by size; at most three sizes on one screen. 11 and 13 are the system's small and
/// regular sizes.
public enum TextRole: CaseIterable, Sendable {
    /// Notes and descriptions.
    case caption
    /// Body text and controls.
    case body
    /// Rows of a sidebar list.
    case listRow
    /// Headings and large search fields.
    case heading
    /// Page titles.
    case title
    /// Introductory text under a display title.
    case lead
    /// The title of a page that greets (the tour's first and last pages).
    case display

    public var size: CGFloat {
        switch self {
        case .caption: 11
        case .body: 13
        case .listRow: 14
        case .heading: 17
        case .title: 22
        case .lead: 14
        case .display: 30
        }
    }

    public func font(_ weight: Font.Weight = .regular) -> Font {
        .system(size: size, weight: weight)
    }

    public func nsFont(_ weight: NSFont.Weight = .regular) -> NSFont {
        .systemFont(ofSize: size, weight: weight)
    }

    var name: String {
        switch self {
        case .caption: "Caption"
        case .body: "Body"
        case .listRow: "List row"
        case .heading: "Heading"
        case .title: "Title"
        case .lead: "Lead"
        case .display: "Display"
        }
    }
}

extension View {
    /// Sets the font to a text role.
    public func textRole(_ role: TextRole, weight: Font.Weight = .regular) -> some View {
        font(role.font(weight))
    }

    /// A text role in the monospaced design, for text to copy as it is (a command, a variable).
    public func codeText(_ role: TextRole = .caption) -> some View {
        font(.system(size: role.size, design: .monospaced))
    }
}
