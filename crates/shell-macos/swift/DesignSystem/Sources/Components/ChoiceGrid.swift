// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// A captioned control per choice, in cells at least `Sizing.choiceCell` wide that wrap onto more
/// lines when the row is narrow. Goes under a form row, at its text inset.
public struct ChoiceGrid<Item: Identifiable, Control: View>: View {
    let items: [Item]
    let caption: (Item) -> String
    let control: (Item) -> Control

    public init(_ items: [Item], caption: @escaping (Item) -> String, @ViewBuilder control: @escaping (Item) -> Control) {
        self.items = items
        self.caption = caption
        self.control = control
    }

    public var body: some View {
        LazyVGrid(
            columns: [GridItem(.adaptive(minimum: Sizing.choiceCell), spacing: Spacing.large, alignment: .leading)],
            alignment: .leading,
            spacing: Spacing.standard
        ) {
            ForEach(items) { item in
                VStack(alignment: .leading, spacing: Spacing.tight) {
                    Text(caption(item))
                        .textRole(.caption)
                        .foregroundStyle(ColorRole.secondaryText)
                        .lineLimit(1)
                        .truncationMode(.tail)
                        .help(caption(item))
                        .accessibilityHidden(true)
                    control(item)
                        .labelsHidden()
                        .fixedSize()
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
        .padding(.horizontal, Spacing.formInset)
        .padding(.bottom, Spacing.medium)
    }
}
