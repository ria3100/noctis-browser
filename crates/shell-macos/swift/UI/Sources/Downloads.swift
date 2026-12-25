// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import AppKit
import DesignSystem
import SwiftUI

private let panelWidth: CGFloat = 340
private let fileIconSide: CGFloat = 32
private let ringDiameter: CGFloat = 19
private let ringLineWidth: CGFloat = 2
private let ringTrackOpacity = 0.25

extension RustBridge {
    func downloads(_ action: DownloadsAction) {
        send(.downloads(action: action))
    }
}

/// The progress ring around the symbol of the downloads button, which AppKit draws.
struct DownloadRingScreen: View {
    let model: OverlayModel<DownloadRingSnapshot>

    var body: some View {
        ZStack {
            if let fraction = model.snapshot.fraction {
                Circle()
                    .stroke(ColorRole.secondaryText.opacity(ringTrackOpacity), lineWidth: ringLineWidth)
                Circle()
                    .trim(from: 0, to: fraction)
                    .stroke(ColorRole.text, lineWidth: ringLineWidth)
                    .rotationEffect(.degrees(-90))
                    .animation(.slide, value: fraction)
            }
        }
        .padding(ringLineWidth / 2)
        .frame(width: ringDiameter, height: ringDiameter)
        .accessibilityHidden(true)
    }
}

/// The downloads popover: the latest downloads and the way to the downloads page.
struct DownloadsScreen: View {
    let model: OverlayModel<DownloadsSnapshot>
    let rust: RustBridge

    var body: some View {
        VStack(alignment: .leading, spacing: Spacing.standard) {
            Text(L10n.downloadsRecent)
                .textRole(.body, weight: .semibold)
                .materialInk()
                .accessibilityAddTraits(.isHeader)
            if model.snapshot.rows.isEmpty {
                Text(L10n.downloadsRecentEmpty)
                    .textRole(.body)
                    .foregroundStyle(ColorRole.secondaryText)
                    .materialInk()
            }
            ForEach(model.snapshot.rows, id: \.id) { row in
                DownloadRowView(row: row, rust: rust)
            }
            Divider()
            Button { rust.downloads(.showAll) } label: {
                Text(L10n.downloadsShowAll).materialInk()
            }
            .buttonStyle(.normal)
        }
        .padding(Spacing.medium)
        .frame(width: panelWidth, alignment: .leading)
        .fixedSize(horizontal: false, vertical: true)
        // Rust sizes the popover to the content.
        .onGeometryChange(for: CGFloat.self, of: \.size.height) { height in
            rust.downloads(.resized(height: height))
        }
    }
}

private struct DownloadRowView: View {
    let row: DownloadRow
    let rust: RustBridge

    var body: some View {
        HStack(spacing: Spacing.standard) {
            icon
                .frame(width: fileIconSide, height: fileIconSide)
                .opacity(row.dimmed ? Sizing.disabledOpacity : 1)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: Spacing.tight) {
                Button { press(.open) } label: {
                    Text(row.name)
                        .textRole(.body)
                        .lineLimit(1)
                        .truncationMode(.middle)
                        .materialInk()
                }
                .buttonStyle(.plain)
                .disabled(!row.canOpen)
                .help(row.name)
                if row.running {
                    Group {
                        if let fraction = row.fraction {
                            ProgressView(value: fraction)
                        } else {
                            ProgressView()
                        }
                    }
                    .progressViewStyle(.linear)
                    .controlSize(.small)
                    .tint(ColorRole.text)
                }
                Text(row.status)
                    .textRole(.caption)
                    .foregroundStyle(ColorRole.secondaryText)
                    .lineLimit(1)
                    .materialInk()
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            ForEach(row.controls, id: \.self) { control in
                IconButton(label(control), symbol: symbol(control)) { press(control) }
                    .materialInk()
            }
        }
    }

    @ViewBuilder private var icon: some View {
        if let base64 = row.icon, let data = Data(base64Encoded: base64), let image = NSImage(data: data) {
            Image(nsImage: image).resizable().scaledToFit()
        }
    }

    private func press(_ control: DownloadControl) {
        rust.downloads(.press(id: row.id, control: control))
    }

    private func label(_ control: DownloadControl) -> String {
        switch control {
        case .open: row.name
        case .reveal: L10n.downloadsShowInFinder
        case .cancel: L10n.downloadsCancel
        case .pause: L10n.downloadsPause
        case .resume: L10n.downloadsResume
        case .retry: L10n.downloadsRetry
        }
    }

    private func symbol(_ control: DownloadControl) -> String {
        switch control {
        case .open: "arrow.up.forward.app"
        case .reveal: "magnifyingglass.circle.fill"
        case .cancel: "xmark.circle.fill"
        case .pause: "pause.circle.fill"
        case .resume: "play.circle.fill"
        case .retry: "arrow.clockwise.circle.fill"
        }
    }
}

/// Makes the ring of the downloads button for view `view` from a JSON `DownloadRingSnapshot`;
/// returns a +1 retained NSView, or null if the snapshot cannot be read.
@_cdecl("noctis_ui_download_ring_view")
public func noctisUIDownloadRingView(_ view: UInt64, _ json: UnsafePointer<UInt8>?, _ len: Int) -> UnsafeMutableRawPointer? {
    guard let snapshot = decode(DownloadRingSnapshot.self, json, len) else { return nil }
    let host = SwiftScreenHost(viewID: view, model: OverlayModel(snapshot), rebuildsOnAppearance: false, measures: false, apply: { model, json, len in
        if let snapshot = decode(DownloadRingSnapshot.self, json, len) { model.snapshot = snapshot }
    }, content: { DownloadRingScreen(model: $0).accessibilityPreview(debugAccessibility) })
    return Unmanaged.passRetained(host as NSView).toOpaque()
}

/// Makes the downloads popover's content for view `view` from a JSON `DownloadsSnapshot`, as tall
/// as it starts; returns a +1 retained NSView, or null if the snapshot cannot be read.
@_cdecl("noctis_ui_downloads_view")
public func noctisUIDownloadsView(_ view: UInt64, _ json: UnsafePointer<UInt8>?, _ len: Int) -> UnsafeMutableRawPointer? {
    guard let snapshot = decode(DownloadsSnapshot.self, json, len) else { return nil }
    let rust = RustBridge(view: view)
    let model = OverlayModel(snapshot)
    let screen = { (model: OverlayModel<DownloadsSnapshot>) in
        DownloadsScreen(model: model, rust: rust).accessibilityPreview(debugAccessibility)
    }
    let host = SwiftScreenHost(viewID: view, model: model, rebuildsOnAppearance: false, measures: false, apply: { model, json, len in
        if let snapshot = decode(DownloadsSnapshot.self, json, len) { model.snapshot = snapshot }
    }, content: { screen($0).frame(maxHeight: .infinity, alignment: .top) })
    // Measured without the frame above, which takes all the height offered.
    let size = NSHostingController(rootView: screen(model)).sizeThatFits(in: NSSize(width: panelWidth, height: .greatestFiniteMagnitude))
    host.setFrameSize(NSSize(width: panelWidth, height: size.height))
    return Unmanaged.passRetained(host as NSView).toOpaque()
}
