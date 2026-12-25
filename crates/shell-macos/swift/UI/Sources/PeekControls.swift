// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import AppKit
import DesignSystem
import SwiftUI

/// The buttons at the trailing end of the link preview's header, on the material AppKit draws.
struct PeekControlsScreen: View {
    let height: CGFloat
    let rust: RustBridge

    var body: some View {
        HStack(spacing: Spacing.standard) {
            Button { rust.send(.peek(action: .openInTab)) } label: {
                Text(L10n.windowPeekOpenInTab).materialInk()
            }
            .buttonStyle(.normal)
            IconButton(L10n.windowPeekClose, symbol: "xmark", size: .toolbar, tooltip: L10n.windowPeekCloseTooltip) {
                rust.send(.peek(action: .close))
            }
            .materialInk()
        }
        .padding(.trailing, Spacing.standard)
        .fixedSize()
        .frame(height: height)
    }
}

/// Makes the link preview's header buttons for view `view` from a JSON `PeekControlsSnapshot`, as
/// wide as they are; returns a +1 retained NSView, or null if the snapshot cannot be read.
@_cdecl("noctis_ui_peek_controls_view")
public func noctisUIPeekControlsView(_ view: UInt64, _ json: UnsafePointer<UInt8>?, _ len: Int) -> UnsafeMutableRawPointer? {
    guard let snapshot = decode(PeekControlsSnapshot.self, json, len) else { return nil }
    let rust = RustBridge(view: view)
    let screen = { (model: OverlayModel<PeekControlsSnapshot>) in
        PeekControlsScreen(height: model.snapshot.height, rust: rust).accessibilityPreview(debugAccessibility)
    }
    let model = OverlayModel(snapshot)
    let host = SwiftScreenHost(viewID: view, model: model, rebuildsOnAppearance: false, measures: false, apply: { model, json, len in
        if let snapshot = decode(PeekControlsSnapshot.self, json, len) { model.snapshot = snapshot }
    }, content: screen)
    host.setFrameSize(NSHostingController(rootView: screen(model)).sizeThatFits(in: NSSize(width: CGFloat.greatestFiniteMagnitude, height: snapshot.height)))
    return Unmanaged.passRetained(host as NSView).toOpaque()
}
