// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// A card of rows on a page: radius 10, the card fill and a border. Rows bring their own insets;
/// pass `padded` for free content.
public struct Card<Content: View>: View {
    let padded: Bool
    let content: Content

    public init(padded: Bool = false, @ViewBuilder content: () -> Content) {
        self.padded = padded
        self.content = content()
    }

    public var body: some View {
        content
            .padding(padded ? Spacing.medium : 0)
            .frame(maxWidth: .infinity, alignment: .leading)
            .surface(.card, in: .rounded(Radius.panel))
            .containerShape(.rounded(Radius.panel))
    }
}

/// A group's heading, with an optional description and an icon (`Sizing.icon`) before it, as an
/// installed item's picture. It starts where the titles of the rows in the card below start.
public struct SectionHeader: View {
    let title: String
    let description: String?
    let icon: Image?

    public init(_ title: String, description: String? = nil, icon: Image? = nil) {
        self.title = title
        self.description = description
        self.icon = icon
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: Spacing.tight) {
            HStack(spacing: Spacing.standard) {
                if let icon {
                    icon
                        .resizable()
                        .interpolation(.high)
                        .frame(width: Sizing.icon, height: Sizing.icon)
                        .accessibilityHidden(true)
                }
                Text(title)
                    .textRole(.body, weight: .semibold)
                    .foregroundStyle(ColorRole.text)
                    .accessibilityAddTraits(.isHeader)
            }
            if let description {
                Text(description)
                    .textRole(.caption)
                    .foregroundStyle(ColorRole.secondaryText)
            }
        }
        .padding(.horizontal, Spacing.formInset)
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// The title of a form page. It starts where the section headings and the text of rows start.
public struct FormTitle: View {
    let title: String

    public init(_ title: String) {
        self.title = title
    }

    public var body: some View {
        Text(title)
            .textRole(.title, weight: .bold)
            .foregroundStyle(ColorRole.text)
            .accessibilityAddTraits(.isHeader)
            .padding(.horizontal, Spacing.formInset)
            .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// A heading and a card of rows with lines between them, the unit forms are made of. A pane's
/// first section may go without a heading.
public struct FormSection<Content: View>: View {
    let title: String?
    let description: String?
    let icon: Image?
    let content: Content

    public init(_ title: String?, description: String? = nil, icon: Image? = nil, @ViewBuilder content: () -> Content) {
        self.title = title
        self.description = description
        self.icon = icon
        self.content = content()
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: Spacing.standard) {
            if let title {
                SectionHeader(title, description: description, icon: icon)
            }
            Card {
                Group(subviews: content) { rows in
                    VStack(spacing: 0) {
                        ForEach(Array(rows.enumerated()), id: \.element.id) { index, row in
                            if index > 0 { Divider() }
                            row
                        }
                    }
                }
            }
        }
    }
}
