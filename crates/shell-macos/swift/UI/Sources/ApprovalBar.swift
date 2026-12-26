// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import AppKit
import DesignSystem
import SwiftUI

/// What the bar measured: whether all of the text is on screen, and in what.
private struct Measure: Equatable {
    var shown: UInt64
    var bar: CGSize
    var shownHeight: CGFloat
    var fullHeight: CGFloat
    /// Height of everything in the bar, buttons included, when it stacks.
    var contentHeight: CGFloat
    var cutOff: Bool

    /// Whether all of the text is on screen, as far as both Rust and this view can tell.
    var whole: Bool {
        !cutOff && shownHeight >= fullHeight - 0.5 && shownHeight <= bar.height + 0.5 && contentHeight <= bar.height + 0.5
    }
}

extension RustBridge {
    fileprivate func approval(_ action: ApprovalAction) {
        send(.approval(action: action))
    }
}

/// The confirmation at the top of the page. No button is the default one, so Return allows nothing.
struct ApprovalBarScreen: View {
    let model: OverlayModel<ApprovalBarSnapshot>
    let rust: RustBridge
    @State private var bar = CGSize.zero
    @State private var shownHeight: CGFloat = 0
    @State private var fullHeight: CGFloat = 0
    @State private var contentHeight: CGFloat = 0

    var body: some View {
        let snapshot = model.snapshot
        let measure = Measure(shown: snapshot.shown, bar: bar, shownHeight: shownHeight, fullHeight: fullHeight,
                              contentHeight: snapshot.stacked ? contentHeight : 0, cutOff: snapshot.cutOff)
        // The button's title and what pressing it asks for come from the same value: what was
        // drawn, even if the bar has changed by the time of the press.
        let second: ApprovalChoice = measure.whole ? .allow : .read
        let title = allowTitle(whole: measure.whole)
        let drawn = snapshot.shown
        Group {
            if snapshot.stacked {
                VStack(spacing: Spacing.standard) {
                    HStack(spacing: Spacing.standard) {
                        icon
                        text
                    }
                    let buttons = snapshot.column
                        ? AnyLayout(VStackLayout(spacing: Spacing.standard))
                        : AnyLayout(HStackLayout(spacing: Spacing.standard))
                    buttons {
                        button(L10n.agentApprovalDeny, .normal, snapshot.column) { press(.deny, drawn) }
                        button(title, .primary, snapshot.column) { press(second, drawn) }
                    }
                    .frame(maxWidth: .infinity, alignment: .trailing)
                }
                .padding(.top, Spacing.medium)
                .padding(.bottom, Spacing.standard)
                .padding(.horizontal, Spacing.standard)
                .fixedSize(horizontal: false, vertical: true)
                .onGeometryChange(for: CGFloat.self, of: \.size.height) { contentHeight = $0 }
            } else {
                HStack(spacing: Spacing.standard) {
                    icon
                    text
                    button(L10n.agentApprovalDeny, .normal, false) { press(.deny, drawn) }
                    button(title, .primary, false) { press(second, drawn) }
                }
                .padding(.leading, Spacing.medium)
                .padding(.trailing, Spacing.standard)
            }
        }
        .frame(minWidth: 0, maxWidth: .infinity, minHeight: 0, maxHeight: .infinity)
        .onGeometryChange(for: CGSize.self, of: \.size) { bar = $0 }
        .floatingGlass(.reading, in: RoundedRectangle.rounded(Radius.floating))
        .onChange(of: measure, initial: true) { _, measure in
            guard measure.shownHeight > 0, measure.fullHeight > 0 else { return }
            rust.approval(.fit(shown: measure.shown, width: measure.bar.width, height: measure.bar.height, fits: measure.whole))
        }
    }

    private var icon: some View {
        Image(systemName: "hand.raised.fill")
            .foregroundStyle(ColorRole.warning)
            .accessibilityLabel(L10n.windowAgentApprovalTitle)
    }

    private var text: some View {
        message
            .lineLimit(Int(model.snapshot.maxLines))
            .onGeometryChange(for: CGFloat.self, of: \.size.height) { shownHeight = $0 }
            // The same text with all the lines it wants, to compare.
            .background(alignment: .top) {
                message
                    .fixedSize(horizontal: false, vertical: true)
                    .onGeometryChange(for: CGFloat.self, of: \.size.height) { fullHeight = $0 }
                    .hidden()
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .help(model.snapshot.text)
    }

    /// A button as wide as its title, or in a column as wide as the bar with the title wrapped.
    private func button(_ title: String, _ style: TextButtonStyle.Kind, _ column: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            if column {
                Text(title)
                    .lineLimit(nil)
                    .multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity)
            } else {
                Text(title).fixedSize()
            }
        }
        .buttonStyle(TextButtonStyle(style))
        .disabled(!model.snapshot.armed)
    }

    private var message: some View {
        Text(model.snapshot.text).textRole(.caption)
    }

    private func allowTitle(whole: Bool) -> String {
        if !whole { return L10n.agentApprovalReadInColumn }
        return model.snapshot.perSite ? L10n.agentApprovalAllowSite : L10n.agentApprovalAllowOnce
    }

    private func press(_ choice: ApprovalChoice, _ shown: UInt64) {
        rust.approval(.press(shown: shown, choice: choice))
    }
}

/// Makes the confirmation bar for view `view` from a JSON `ApprovalBarSnapshot`; returns a +1
/// retained NSView, or null if the snapshot cannot be read.
@_cdecl("noctis_ui_approval_bar_view")
public func noctisUIApprovalBarView(_ view: UInt64, _ json: UnsafePointer<UInt8>?, _ len: Int) -> UnsafeMutableRawPointer? {
    guard let snapshot = decode(ApprovalBarSnapshot.self, json, len) else { return nil }
    let rust = RustBridge(view: view)
    let host = SwiftScreenHost(viewID: view, model: OverlayModel(snapshot), rebuildsOnAppearance: false, measures: false, apply: { model, json, len in
        if let snapshot = decode(ApprovalBarSnapshot.self, json, len) { model.snapshot = snapshot }
    }, content: { ApprovalBarScreen(model: $0, rust: rust).accessibilityPreview(debugAccessibility) })
    return Unmanaged.passRetained(host as NSView).toOpaque()
}
