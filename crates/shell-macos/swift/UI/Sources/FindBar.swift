// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import AppKit
import DesignSystem
import SwiftUI

extension RustBridge {
    func findBar(_ action: FindBarAction) {
        send(.findBar(action: action))
    }
}

/// The find bar: Rust searches and counts, the screen keeps the text being typed.
@MainActor @Observable
final class FindBarModel {
    private(set) var snapshot: FindBarSnapshot
    /// Sent as it changes, so that it reaches Rust before a Return typed right after it.
    var query: String {
        didSet {
            if query != oldValue, !applying { rust.findBar(.query(text: query)) }
        }
    }
    @ObservationIgnored private var applying = false
    let rust: RustBridge

    init(snapshot: FindBarSnapshot, rust: RustBridge) {
        self.snapshot = snapshot
        query = snapshot.query
        self.rust = rust
    }

    func apply(_ snapshot: FindBarSnapshot) {
        if snapshot.revision != self.snapshot.revision {
            applying = true
            query = snapshot.query
            applying = false
        }
        self.snapshot = snapshot
    }

    /// Return finds the next match, the previous one with Shift; Esc closes the bar.
    func command(_ selector: Selector) -> Bool {
        switch selector {
        case #selector(NSResponder.insertNewline(_:)):
            rust.findBar(.next(backward: NSApp.currentEvent?.modifierFlags.contains(.shift) ?? false))
        case #selector(NSResponder.cancelOperation(_:)):
            rust.findBar(.close)
        default:
            return false
        }
        return true
    }
}

/// The narrowest the bar shows the match count, and Match Case, beside its field.
private let countWidth: CGFloat = 300
private let caseWidth: CGFloat = 240

struct FindBarScreen: View {
    @Bindable var model: FindBarModel

    var body: some View {
        // A narrow bar leaves parts out, so Previous, Next and Close stay in it. The field stays the
        // same view at every width, keeping its text and focus.
        GeometryReader { proxy in
            bar(width: proxy.size.width)
                .frame(width: proxy.size.width, height: proxy.size.height)
        }
        .floatingGlass(.reading, in: Capsule())
    }

    private func bar(width: CGFloat) -> some View {
        HStack(spacing: width >= caseWidth ? Spacing.standard : Spacing.tight) {
            SearchField(
                L10n.windowFindPlaceholder, text: $model.query, clearLabel: L10n.windowSearchFieldClear,
                placeholder: L10n.windowFindPlaceholder, onCommand: { model.command($0) }
            )
            if width >= countWidth, !model.snapshot.count.isEmpty {
                Text(model.snapshot.count)
                    .textRole(.caption)
                    .monospacedDigit()
                    .foregroundStyle(.readableSecondary)
                    .lineLimit(1)
                    .fixedSize()
            }
            if width >= caseWidth {
                IconButton(L10n.windowFindCaseSensitive, symbol: "textformat", isOn: model.snapshot.caseSensitive) {
                    model.rust.findBar(.toggleCase)
                }
            }
            IconButton(L10n.windowFindPrevious, symbol: "chevron.up") { model.rust.findBar(.next(backward: true)) }
            IconButton(L10n.windowFindNext, symbol: "chevron.down") { model.rust.findBar(.next(backward: false)) }
            IconButton(L10n.windowFindClose, symbol: "xmark") { model.rust.findBar(.close) }
        }
        .padding(.horizontal, width >= caseWidth ? Spacing.standard : Spacing.tight)
    }
}

/// Makes the find bar for view `view` from a JSON `FindBarSnapshot`; returns a +1 retained
/// NSView, or null if the snapshot cannot be read.
@_cdecl("noctis_ui_find_bar_view")
public func noctisUIFindBarView(_ view: UInt64, _ json: UnsafePointer<UInt8>?, _ len: Int) -> UnsafeMutableRawPointer? {
    guard let snapshot = decode(FindBarSnapshot.self, json, len) else { return nil }
    let model = FindBarModel(snapshot: snapshot, rust: RustBridge(view: view))
    let host = SwiftScreenHost(viewID: view, model: model, rebuildsOnAppearance: true, measures: false, apply: { model, json, len in
        if let snapshot = decode(FindBarSnapshot.self, json, len) { model.apply(snapshot) }
    }, content: { FindBarScreen(model: $0).accessibilityPreview(debugAccessibility) })
    return Unmanaged.passRetained(host as NSView).toOpaque()
}
