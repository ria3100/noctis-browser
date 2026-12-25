// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import DesignSystem
import SwiftUI

/// A part over the page that only shows what Rust sends.
@MainActor @Observable
final class OverlayModel<Snapshot> {
    var snapshot: Snapshot

    init(_ snapshot: Snapshot) {
        self.snapshot = snapshot
    }
}

/// The URL of the link under the pointer; Rust has already cut it to fit.
struct LinkStatusScreen: View {
    let model: OverlayModel<LinkStatusSnapshot>

    var body: some View {
        Text(model.snapshot.text)
            .textRole(.caption)
            // Read to check where a link goes, so in the text color.
            .foregroundStyle(ColorRole.text)
            .lineLimit(1)
            .padding(.horizontal, Spacing.medium)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
            .floatingGlass(.reading, in: Capsule())
    }
}

/// A short notice, such as after copying. Rust sizes it and hides it.
struct NoticeScreen: View {
    let model: OverlayModel<NoticeSnapshot>

    var body: some View {
        HStack(spacing: Spacing.standard) {
            Image(systemName: model.snapshot.symbol)
                .font(TextRole.body.font())
                .foregroundStyle(tint)
                // Rust sizes the notice with the same width.
                .frame(width: Sizing.icon)
                .accessibilityHidden(true)
            Text(model.snapshot.text)
                .textRole(.caption)
                .lineLimit(1)
        }
        .padding(.horizontal, Spacing.medium)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .floatingGlass(.reading, in: Capsule())
    }

    private var tint: Color {
        switch model.snapshot.tone {
        case .done: ColorRole.success
        case .hint: ColorRole.secondaryText
        case .failed: ColorRole.warning
        }
    }
}

private func overlay<Snapshot: Decodable, Content: View>(
    _ view: UInt64, _ json: UnsafePointer<UInt8>?, _ len: Int,
    content: @escaping (OverlayModel<Snapshot>) -> Content
) -> UnsafeMutableRawPointer? {
    guard let snapshot = decode(Snapshot.self, json, len) else { return nil }
    let host = SwiftScreenHost(viewID: view, model: OverlayModel(snapshot), rebuildsOnAppearance: true, measures: false, apply: { model, json, len in
        if let snapshot = decode(Snapshot.self, json, len) { model.snapshot = snapshot }
    }, content: { content($0).accessibilityPreview(debugAccessibility) })
    return Unmanaged.passRetained(host as NSView).toOpaque()
}

/// Makes the link status for view `view` from a JSON `LinkStatusSnapshot`; returns a +1
/// retained NSView, or null if the snapshot cannot be read.
@_cdecl("noctis_ui_link_status_view")
public func noctisUILinkStatusView(_ view: UInt64, _ json: UnsafePointer<UInt8>?, _ len: Int) -> UnsafeMutableRawPointer? {
    overlay(view, json, len) { LinkStatusScreen(model: $0) }
}

/// Makes a notice for view `view` from a JSON `NoticeSnapshot`; returns a +1 retained NSView, or
/// null if the snapshot cannot be read.
@_cdecl("noctis_ui_notice_view")
public func noctisUINoticeView(_ view: UInt64, _ json: UnsafePointer<UInt8>?, _ len: Int) -> UnsafeMutableRawPointer? {
    overlay(view, json, len) { NoticeScreen(model: $0) }
}
