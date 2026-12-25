// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import AppKit
import DesignSystem
import SwiftUI

extension SwitcherRow: Identifiable {}

/// The list shown while ⌃ is held. Rust takes the keys; this only draws the rows.
@MainActor @Observable
final class SwitcherModel {
    var snapshot: SwitcherSnapshot
    /// The list scrolls when the highlight changes, so it is given only once the list is shown.
    var shown = false

    init(snapshot: SwitcherSnapshot) {
        self.snapshot = snapshot
    }
}

struct SwitcherScreen: View {
    let model: SwitcherModel

    var body: some View {
        let rows = model.snapshot.rows
        FloatingList(
            rows, highlighted: model.shown ? rows.firstIndex { $0.id == model.snapshot.selected } : nil,
            maxRows: Int(model.snapshot.maxRows)
        ) { row, highlighted in
            ListRow(
                row.title,
                image: row.icon.flatMap { Data(base64Encoded: $0) }.flatMap { NSImage(data: $0) }.map { Image(nsImage: $0) },
                symbol: "globe",
                isSelected: highlighted
            ) {}
        }
        .containerShape(.rounded(Radius.floating))
        .allowsHitTesting(false)
        .onAppear { model.shown = true }
    }
}

/// Makes the tab switcher's list for view `view` from a JSON `SwitcherSnapshot`; returns a +1
/// retained NSView, or null if the snapshot cannot be read.
@_cdecl("noctis_ui_switcher_view")
public func noctisUISwitcherView(_ view: UInt64, _ json: UnsafePointer<UInt8>?, _ len: Int) -> UnsafeMutableRawPointer? {
    guard let snapshot = decode(SwitcherSnapshot.self, json, len) else { return nil }
    let model = SwitcherModel(snapshot: snapshot)
    let host = SwiftScreenHost(viewID: view, model: model, rebuildsOnAppearance: true, measures: false, apply: { model, json, len in
        if let snapshot = decode(SwitcherSnapshot.self, json, len) { model.snapshot = snapshot }
    }, content: { SwitcherScreen(model: $0).accessibilityPreview(debugAccessibility) })
    return Unmanaged.passRetained(host as NSView).toOpaque()
}
