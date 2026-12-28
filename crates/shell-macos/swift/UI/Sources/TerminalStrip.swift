// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import AppKit
import DesignSystem
import SwiftUI

private let stripHeight: CGFloat = 24
private let titleMaxWidth: CGFloat = 180
/// The slot of the close button or the activity dot.
private let accessoryWidth: CGFloat = 16
private let closePointSize: CGFloat = 10
private let dotSide: CGFloat = 7
private let blinkDuration = 0.8
private let blinkMinOpacity = 0.25

extension RustBridge {
    fileprivate func strip(_ action: TerminalStripAction) {
        send(.terminalStrip(action: action))
    }
}

/// Switches between the current space's terminals.
struct TerminalStripScreen: View {
    let model: OverlayModel<TerminalStripSnapshot>
    let rust: RustBridge

    var body: some View {
        HStack(spacing: Spacing.small) {
            ForEach(model.snapshot.items, id: \.id) { item in
                TerminalStripItemView(item: item, rust: rust)
            }
            if model.snapshot.canAdd {
                Button { rust.strip(.new) } label: {
                    Image(systemName: "plus")
                        .foregroundStyle(ColorRole.secondaryText)
                        .materialInk()
                        .frame(width: accessoryWidth, height: stripHeight)
                        .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .help(L10n.terminalStripAdd)
                .accessibilityLabel(L10n.terminalStripAdd)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .frame(height: stripHeight)
        // A click in an inactive window switches at once.
        .allowsWindowActivationEvents(true)
    }
}

private struct TerminalStripItemView: View {
    let item: TerminalStripItem
    let rust: RustBridge
    @State private var hovered = false

    var body: some View {
        HStack(spacing: Spacing.small) {
            Button { rust.strip(.select(id: item.id)) } label: {
                HStack(spacing: Spacing.standard) {
                    Image(systemName: "terminal")
                        .foregroundStyle(ColorRole.secondaryText)
                        .frame(width: Sizing.icon, height: Sizing.icon)
                        .accessibilityHidden(true)
                    CappedWidth(width: titleMaxWidth) {
                        Text(item.title)
                            .textRole(.caption)
                            .foregroundStyle(item.selected ? ColorRole.text : ColorRole.secondaryText)
                            .lineLimit(1)
                    }
                }
                .materialInk()
                .frame(height: stripHeight)
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityAddTraits(item.selected ? .isSelected : [])
            .accessibilityAction(named: L10n.terminalClose) { rust.strip(.close(id: item.id)) }
            ZStack {
                if hovered {
                    Button { rust.strip(.close(id: item.id)) } label: {
                        Image(systemName: "xmark")
                            .font(.system(size: closePointSize, weight: .regular))
                            .foregroundStyle(ColorRole.secondaryText)
                            .materialInk()
                            .frame(width: accessoryWidth, height: stripHeight)
                            .contentShape(.rect)
                    }
                    .buttonStyle(.plain)
                    .help(L10n.terminalClose)
                    .accessibilityLabel(L10n.terminalClose)
                } else if item.working {
                    ActivityDot(color: Color(nsColor: .systemYellow), blinks: true)
                } else if item.attention {
                    ActivityDot(color: ColorRole.accent, blinks: false)
                }
            }
            .frame(width: accessoryWidth)
        }
        .padding(.leading, Spacing.standard)
        .padding(.trailing, Spacing.small)
        .frame(height: stripHeight)
        .background {
            if item.selected {
                RoundedRectangle.rounded(Radius.row).fill(Fill.selected).selectedEdge(in: RoundedRectangle.rounded(Radius.row))
            }
        }
        .help(item.tooltip)
        .onHover { hovered = $0 }
        .contextMenu {
            Button(L10n.terminalClose) { rust.strip(.close(id: item.id)) }
        }
    }
}

/// Offers its content at most `width`, and takes only what the content then uses.
private struct CappedWidth: Layout {
    let width: CGFloat

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache _: inout ()) -> CGSize {
        let offered = ProposedViewSize(width: min(proposal.width ?? width, width), height: proposal.height)
        return subviews.first?.sizeThatFits(offered) ?? .zero
    }

    func placeSubviews(in bounds: CGRect, proposal _: ProposedViewSize, subviews: Subviews, cache _: inout ()) {
        subviews.first?.place(at: bounds.origin, proposal: ProposedViewSize(bounds.size))
    }
}

/// A terminal's program at work (blinking) or waiting for attention.
private struct ActivityDot: View {
    let color: Color
    let blinks: Bool
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        // A new dot each time this changes: a repeating animation ends only with its view.
        let pulses = blinks && !reduceMotion
        PulsingDot(color: color, pulses: pulses).id(pulses)
    }
}

private struct PulsingDot: View {
    let color: Color
    let pulses: Bool
    @State private var dim = false

    var body: some View {
        Circle()
            .fill(color)
            .frame(width: dotSide, height: dotSide)
            .opacity(dim ? blinkMinOpacity : 1)
            .onAppear {
                guard pulses else { return }
                withAnimation(.easeInOut(duration: blinkDuration).repeatForever()) { dim = true }
            }
            .accessibilityHidden(true)
    }
}

/// Makes the terminal strip for view `view` from a JSON `TerminalStripSnapshot`; returns a +1
/// retained NSView, or null if the snapshot cannot be read.
@_cdecl("noctis_ui_terminal_strip_view")
public func noctisUITerminalStripView(_ view: UInt64, _ json: UnsafePointer<UInt8>?, _ len: Int) -> UnsafeMutableRawPointer? {
    guard let snapshot = decode(TerminalStripSnapshot.self, json, len) else { return nil }
    let rust = RustBridge(view: view)
    let host = SwiftScreenHost(viewID: view, model: OverlayModel(snapshot), rebuildsOnAppearance: false, measures: false, apply: { model, json, len in
        if let snapshot = decode(TerminalStripSnapshot.self, json, len) { model.snapshot = snapshot }
    }, content: { TerminalStripScreen(model: $0, rust: rust).accessibilityPreview(debugAccessibility) })
    return Unmanaged.passRetained(host as NSView).toOpaque()
}
