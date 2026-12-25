// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

extension View {
    /// Fades out the top or bottom edge of a scroll view while more content lies beyond it, over
    /// one row by default. Size the scroll view to a whole number of rows, so the faded row is a
    /// full one and no text is cut.
    public func fadingScrollEdges(length: CGFloat = Sizing.row) -> some View {
        modifier(ScrollFade(length: length))
    }
}

private struct ScrollFade: ViewModifier {
    let length: CGFloat
    @State private var edges = ScrollEdges()

    func body(content: Content) -> some View {
        content
            .onScrollGeometryChange(for: ScrollEdges.self) { ScrollEdges($0) } action: { _, new in
                edges = new
            }
            .mask {
                VStack(spacing: 0) {
                    LinearGradient(colors: [.black.opacity(edges.moreAbove ? 0 : 1), .black], startPoint: .top, endPoint: .bottom)
                        .frame(height: length)
                    Color.black
                    LinearGradient(colors: [.black, .black.opacity(edges.moreBelow ? 0 : 1)], startPoint: .top, endPoint: .bottom)
                        .frame(height: length)
                }
            }
    }
}

private struct ScrollEdges: Equatable {
    var moreAbove = false
    var moreBelow = false

    init() {}

    init(_ geometry: ScrollGeometry) {
        // A few points of slack: a morphing container nudges the offset while it opens.
        moreAbove = geometry.contentOffset.y > Spacing.small
        moreBelow = geometry.contentOffset.y + geometry.containerSize.height < geometry.contentSize.height - Spacing.small
    }
}
