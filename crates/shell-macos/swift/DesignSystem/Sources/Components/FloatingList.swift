// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// A list that floats over content under the control it belongs to (suggestions under a search
/// field): reading glass, whole rows with an even inset, fading edges while it scrolls, and the
/// highlighted row kept in view with a row of context past it.
public struct FloatingList<Item: Identifiable, Row: View>: View {
    let items: [Item]
    let highlighted: Int?
    let maxRows: Int
    let row: (Item, Bool) -> Row

    /// - Parameters:
    ///   - highlighted: The index of the row the keyboard is on, if any.
    ///   - maxRows: Rows shown before the list scrolls.
    ///   - row: Makes a row (usually a `ListRow`) and says whether it is highlighted.
    public init(_ items: [Item], highlighted: Int? = nil, maxRows: Int = 8, @ViewBuilder row: @escaping (Item, Bool) -> Row) {
        self.items = items
        self.highlighted = highlighted
        self.maxRows = maxRows
        self.row = row
    }

    public var body: some View {
        let rows = CGFloat(min(max(items.count, 1), maxRows))
        ScrollViewReader { proxy in
            ScrollView {
                VStack(spacing: 0) {
                    ForEach(Array(items.enumerated()), id: \.element.id) { index, item in
                        row(item, index == highlighted).id(item.id)
                    }
                }
            }
            .scrollIndicators(.automatic)
            .frame(height: rows * Sizing.row)
            .fadingScrollEdges()
            .padding(Spacing.standard)
            .onChange(of: highlighted) { old, new in
                guard let new else { return }
                let ahead = new + (new >= (old ?? 0) ? 1 : -1)
                let target = items.indices.contains(ahead) ? ahead : new
                if items.indices.contains(target) { proxy.scrollTo(items[target].id) }
            }
        }
        .floatingGlass(.reading, in: .rounded(Radius.floating))
    }
}
