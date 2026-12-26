// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// A clickable list row, 32 tall: a 16-point icon, the title, and a detail at the trailing end in
/// the caption size and the secondary color. VoiceOver reads it as one button named with the title,
/// or with `label` when it has a detail.
public struct ListRow: View {
    let title: String
    let image: Image?
    let symbol: String?
    let detail: String?
    let isSelected: Bool
    let label: String
    let tooltip: String?
    let action: () -> Void

    /// - Parameters:
    ///   - image: Drawn in place of `symbol` (a site's icon).
    ///   - tooltip: Shown under the pointer in place of the title (the page's URL).
    public init(_ title: String, image: Image? = nil, symbol: String? = nil, isSelected: Bool = false, tooltip: String? = nil, action: @escaping () -> Void) {
        self.title = title
        self.image = image
        self.symbol = symbol
        self.detail = nil
        self.isSelected = isSelected
        self.label = title
        self.tooltip = tooltip
        self.action = action
    }

    /// - Parameters:
    ///   - label: What VoiceOver reads: the title and the detail, put together by the caller in
    ///     the user's language.
    public init(_ title: String, image: Image? = nil, symbol: String? = nil, detail: String, label: String, isSelected: Bool = false, tooltip: String? = nil, action: @escaping () -> Void) {
        self.title = title
        self.image = image
        self.symbol = symbol
        self.detail = detail
        self.isSelected = isSelected
        self.label = label
        self.tooltip = tooltip
        self.action = action
    }

    private var titleText: some View {
        Text(title)
            .textRole(.body)
            .lineLimit(1)
            .truncationMode(.tail)
    }

    public var body: some View {
        Button(action: action) {
            HStack(spacing: Spacing.standard) {
                if let image {
                    image
                        .resizable()
                        .scaledToFit()
                        .frame(width: Sizing.icon, height: Sizing.icon)
                } else if let symbol {
                    Image(systemName: symbol)
                        .font(TextRole.body.font())
                        .foregroundStyle(ColorRole.secondaryText)
                        .frame(width: Sizing.icon)
                }
                if let detail {
                    TitleAndDetail(spacing: Spacing.standard) {
                        titleText
                        Text(detail)
                            .textRole(.caption)
                            .foregroundStyle(.readableSecondary)
                            .lineLimit(1)
                            .truncationMode(.middle)
                    }
                } else {
                    titleText
                }
            }
            .padding(.horizontal, Spacing.standard)
            .help(tooltip ?? title)
        }
        .buttonStyle(.row(selected: isSelected))
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(label)
        .accessibilityAddTraits(isSelected ? [.isButton, .isSelected] : .isButton)
        .accessibilityAction(.default, action)
    }
}

/// A title at the leading edge and its detail at the trailing one. When both do not fit, the
/// detail keeps up to a third of the width and the title takes the rest.
private struct TitleAndDetail: Layout {
    /// Between the two. Layout is measured off the main actor, so it is passed in.
    let spacing: CGFloat

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let sizes = subviews.map { $0.sizeThatFits(.unspecified) }
        let ideal = sizes.reduce(spacing) { $0 + $1.width }
        return CGSize(width: proposal.width ?? ideal, height: sizes.map(\.height).max() ?? 0)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        guard subviews.count == 2 else { return }
        let ideal = subviews.map { $0.sizeThatFits(.unspecified).width }
        let available = max(bounds.width - spacing, 0)
        let title = max(min(ideal[0], available - min(ideal[1], bounds.width / 3)), 0)
        let detail = max(min(ideal[1], available - title), 0)
        subviews[0].place(
            at: CGPoint(x: bounds.minX, y: bounds.midY), anchor: .leading,
            proposal: ProposedViewSize(width: title, height: bounds.height)
        )
        subviews[1].place(
            at: CGPoint(x: bounds.maxX, y: bounds.midY), anchor: .trailing,
            proposal: ProposedViewSize(width: detail, height: bounds.height)
        )
    }
}
