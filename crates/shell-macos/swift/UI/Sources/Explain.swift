// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import AppKit
import DesignSystem
import SwiftUI

private let popoverWidth: CGFloat = 360

/// The popover under the selected text: its explanation, and the way to go on with the agent.
struct ExplainScreen: View {
    let model: OverlayModel<ExplainSnapshot>
    let rust: RustBridge

    var body: some View {
        VStack(alignment: .leading, spacing: Spacing.standard) {
            Text(model.snapshot.text)
                .textRole(.body)
                .textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
                .materialInk()
            if model.snapshot.busy {
                ProgressView()
                    .controlSize(.small)
            }
            Button { rust.send(.explain(action: .continueInChat)) } label: {
                Text(L10n.agentExplainContinue).materialInk()
            }
            .buttonStyle(.normal)
        }
        .padding(Spacing.medium)
        .frame(width: popoverWidth, alignment: .leading)
        .fixedSize(horizontal: false, vertical: true)
        // Rust sizes the popover to the content.
        .onGeometryChange(for: CGFloat.self, of: \.size.height) { height in
            rust.send(.explain(action: .resized(height: height)))
        }
    }
}

/// Makes the explanation popover's content for view `view` from a JSON `ExplainSnapshot`, as tall
/// as it starts; returns a +1 retained NSView, or null if the snapshot cannot be read.
@_cdecl("noctis_ui_explain_view")
public func noctisUIExplainView(_ view: UInt64, _ json: UnsafePointer<UInt8>?, _ len: Int) -> UnsafeMutableRawPointer? {
    guard let snapshot = decode(ExplainSnapshot.self, json, len) else { return nil }
    let rust = RustBridge(view: view)
    let model = OverlayModel(snapshot)
    let screen = { (model: OverlayModel<ExplainSnapshot>) in
        ExplainScreen(model: model, rust: rust).accessibilityPreview(debugAccessibility)
    }
    let host = SwiftScreenHost(viewID: view, model: model, rebuildsOnAppearance: false, measures: false, apply: { model, json, len in
        if let snapshot = decode(ExplainSnapshot.self, json, len) { model.snapshot = snapshot }
    }, content: { screen($0).frame(maxHeight: .infinity, alignment: .top) })
    // Measured without the frame above, which takes all the height offered.
    let size = NSHostingController(rootView: screen(model)).sizeThatFits(in: NSSize(width: popoverWidth, height: .greatestFiniteMagnitude))
    host.setFrameSize(NSSize(width: popoverWidth, height: size.height))
    return Unmanaged.passRetained(host as NSView).toOpaque()
}
