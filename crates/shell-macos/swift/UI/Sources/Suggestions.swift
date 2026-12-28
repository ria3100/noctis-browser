// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import AppKit
import DesignSystem
import NoctisUIBridge
import SwiftUI

/// The sizes of the suggestion rows.
private enum SuggestionLayout {
    /// A detail with less room than this is left out.
    static let detailMinimum: CGFloat = 40
    static let row: CGFloat = 30
    static let padding: CGFloat = Spacing.small
    static let iconLeading: CGFloat = 10
    static let icon: CGFloat = 16
    static let iconGap: CGFloat = 8
    static let trailing: CGFloat = 10
    static let textGap: CGFloat = Spacing.standard
    static let symbolSize: CGFloat = 13
    static let textSize: CGFloat = 13
}

@MainActor @Observable
final class SuggestionsModel {
    private(set) var suggestions: Suggestions

    init(suggestions: Suggestions) {
        self.suggestions = suggestions
    }

    func apply(_ suggestions: Suggestions) {
        self.suggestions = suggestions
    }
}

struct SuggestionsView: View {
    let model: SuggestionsModel

    var body: some View {
        let selected = model.suggestions.selected.map(Int.init)
        VStack(spacing: 0) {
            ForEach(Array(model.suggestions.rows.enumerated()), id: \.offset) { index, row in
                SuggestionRowView(row: row, selected: index == selected)
            }
            Spacer(minLength: 0)
        }
        .padding(SuggestionLayout.padding)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
    }
}

private struct SuggestionRowView: View {
    let row: SuggestionRow
    let selected: Bool

    var body: some View {
        HStack(spacing: 0) {
            Image(systemName: row.symbol)
                .font(.system(size: SuggestionLayout.symbolSize))
                .foregroundStyle(ColorRole.secondaryText)
                .materialInk()
                .frame(width: SuggestionLayout.icon, height: SuggestionLayout.icon)
                .padding(.leading, SuggestionLayout.iconLeading)
                .padding(.trailing, SuggestionLayout.iconGap)
                .accessibilityLabel(row.description)
            HStack(spacing: SuggestionLayout.textGap) {
                Text(row.title)
                    .foregroundStyle(ColorRole.text)
                    .layoutPriority(1)
                if !row.detail.isEmpty {
                    UnlessCramped(minimum: SuggestionLayout.detailMinimum) {
                        Text(row.detail)
                            .foregroundStyle(ColorRole.secondaryText)
                            .materialInk()
                    }
                    .clipped()
                }
            }
            .font(.system(size: SuggestionLayout.textSize))
            .lineLimit(1)
            .truncationMode(.tail)
            Spacer(minLength: SuggestionLayout.trailing)
        }
        .frame(height: SuggestionLayout.row)
        .background {
            if selected {
                RoundedRectangle.rounded(Radius.row).fill(Fill.selected).selectedEdge(in: RoundedRectangle.rounded(Radius.row))
            }
        }
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}

/// Gives its child no width rather than less than `minimum`, where only a stray mark would show.
private struct UnlessCramped: Layout {
    let minimum: CGFloat

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let ideal = subviews[0].sizeThatFits(.unspecified)
        guard let width = proposal.width, width < min(ideal.width, minimum) else {
            return subviews[0].sizeThatFits(proposal)
        }
        return CGSize(width: 0, height: ideal.height)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        subviews[0].place(at: bounds.origin, proposal: ProposedViewSize(bounds.size))
    }
}

/// The rows in the suggestions panel. The panel never becomes key, so the first click counts; a
/// press opens the row under it.
final class SuggestionsHostingView: NSHostingView<SuggestionsView>, SnapshotReceiver {
    let viewID: UInt64
    let model: SuggestionsModel
    let rust: RustBridge

    init(viewID: UInt64, model: SuggestionsModel) {
        self.viewID = viewID
        self.model = model
        rust = RustBridge(view: viewID)
        super.init(rootView: SuggestionsView(model: model))
        sizingOptions = []
    }

    @available(*, unavailable)
    required init(rootView: SuggestionsView) { fatalError() }

    @available(*, unavailable)
    required init?(coder: NSCoder) { nil }

    isolated deinit {
        noctis_ui_view_closed(viewID)
    }

    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    override func hitTest(_ point: NSPoint) -> NSView? {
        guard let superview else { return nil }
        return bounds.contains(convert(point, from: superview)) ? self : nil
    }

    override func mouseDown(with event: NSEvent) {
        let local = convert(event.locationInWindow, from: nil)
        let y = isFlipped ? local.y : bounds.height - local.y
        let index = Int(((y - SuggestionLayout.padding) / SuggestionLayout.row).rounded(.down))
        guard y >= SuggestionLayout.padding, model.suggestions.rows.indices.contains(index) else { return }
        rust.send(.openSuggestion(index: UInt32(index)))
    }

    func receive(_ json: UnsafePointer<UInt8>?, _ len: Int) {
        guard let suggestions = decode(Suggestions.self, json, len) else { return }
        model.apply(suggestions)
    }
}

/// Makes the suggestion rows for view `view` from a JSON `Suggestions`; returns a +1 retained
/// NSView, or null if it cannot be read.
@_cdecl("noctis_ui_suggestions_view")
public func noctisUISuggestionsView(_ view: UInt64, _ json: UnsafePointer<UInt8>?, _ len: Int) -> UnsafeMutableRawPointer? {
    guard let suggestions = decode(Suggestions.self, json, len) else { return nil }
    let host = SuggestionsHostingView(viewID: view, model: SuggestionsModel(suggestions: suggestions))
    host.translatesAutoresizingMaskIntoConstraints = false
    return Unmanaged.passRetained(host as NSView).toOpaque()
}
