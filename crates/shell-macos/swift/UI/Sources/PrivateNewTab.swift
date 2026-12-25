// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import AppKit
import DesignSystem
import NoctisUIBridge
import SwiftUI

private enum PrivateNewTabLayout {
    /// The "+" at AppKit's default symbol size.
    static let plusSize: CGFloat = 13
    static let fade: Double = 0.2
}

@MainActor @Observable
final class PrivateNewTabModel {
    private(set) var row: PrivateNewTab
    var hovered = false
    let rust: RustBridge

    init(row: PrivateNewTab, rust: RustBridge) {
        self.row = row
        self.rust = rust
    }

    func apply(_ row: PrivateNewTab) {
        self.row = row
    }
}

/// The New Tab row at the top of a private window's sidebar, sized like a tab row. Its "+" and
/// title stay dimmed; the title fades out in the narrow sidebar.
struct PrivateNewTabView: View {
    let model: PrivateNewTabModel

    var body: some View {
        // The title is an overlay so that, in the narrow sidebar, it cannot push the "+" aside.
        Image(systemName: "plus")
            .font(.system(size: PrivateNewTabLayout.plusSize))
            .frame(width: Sizing.icon)
            .padding(.leading, SidebarLayout.iconLeading)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
            .overlay(alignment: .leading) {
                Text(model.row.title)
                    .textRole(.listRow)
                    .lineLimit(1)
                    .truncationMode(.tail)
                    .padding(.leading, SidebarLayout.iconLeading + Sizing.icon + SidebarLayout.titleGap)
                    .padding(.trailing, Spacing.standard)
                    .opacity(model.row.compact ? 0 : 1)
            }
            .foregroundStyle(ColorRole.secondaryText)
            .materialInk()
            .clipped()
            .background {
                if model.hovered {
                    RoundedRectangle.rounded(Radius.row).fill(Fill.hover)
                }
            }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(model.row.title)
            .accessibilityAddTraits(.isButton)
            .accessibilityAction { model.rust.send(.privateNewTab(action: .press)) }
            .accessibilityAction(.showMenu) { model.rust.send(.privateNewTab(action: .menu(x: 0, y: 0))) }
            .help(model.row.title)
    }
}

/// Opens a tab when the button goes up over the row, as the AppKit row does, and shows Rust's
/// menu on a right-click or ⌃-click.
final class PrivateNewTabHostingView: NSHostingView<PrivateNewTabView>, SnapshotReceiver {
    let viewID: UInt64
    let model: PrivateNewTabModel
    private var observers: [NSObjectProtocol] = []

    init(viewID: UInt64, model: PrivateNewTabModel) {
        self.viewID = viewID
        self.model = model
        super.init(rootView: PrivateNewTabView(model: model))
        sizingOptions = []
        addTrackingArea(NSTrackingArea(
            rect: .zero, options: [.mouseEnteredAndExited, .mouseMoved, .activeAlways, .inVisibleRect], owner: self
        ))
        observers.append(NotificationCenter.default.addObserver(
            forName: NSMenu.didEndTrackingNotification, object: nil, queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated { self?.refreshHover() }
        })
    }

    @available(*, unavailable)
    required init(rootView: PrivateNewTabView) { fatalError() }

    @available(*, unavailable)
    required init?(coder: NSCoder) { nil }

    isolated deinit {
        observers.forEach(NotificationCenter.default.removeObserver)
        noctis_ui_view_closed(viewID)
    }

    override func hitTest(_ point: NSPoint) -> NSView? {
        guard let superview else { return nil }
        return bounds.contains(convert(point, from: superview)) ? self : nil
    }

    private func pointerInside() -> Bool {
        guard let window else { return false }
        let local = convert(window.mouseLocationOutsideOfEventStream, from: nil)
        return bounds.contains(local)
    }

    func refreshHover() {
        let inside = !isHiddenOrHasHiddenAncestor && pointerInside()
        if model.hovered != inside { model.hovered = inside }
    }

    override func mouseEntered(with event: NSEvent) { refreshHover() }
    override func mouseExited(with event: NSEvent) { refreshHover() }
    override func mouseMoved(with event: NSEvent) { refreshHover() }

    override func mouseDown(with event: NSEvent) {
        if event.modifierFlags.contains(.control) {
            showMenu(at: event)
        }
    }

    override func mouseUp(with event: NSEvent) {
        let inside = bounds.contains(convert(event.locationInWindow, from: nil))
        guard !event.modifierFlags.contains(.control), inside else { return }
        model.rust.send(.privateNewTab(action: .press))
    }

    override func rightMouseDown(with event: NSEvent) {
        showMenu(at: event)
    }

    private func showMenu(at event: NSEvent) {
        let local = convert(event.locationInWindow, from: nil)
        let y = isFlipped ? local.y : bounds.height - local.y
        model.rust.send(.privateNewTab(action: .menu(x: local.x, y: y)))
    }

    func receive(_ json: UnsafePointer<UInt8>?, _ len: Int) {
        guard let row = decode(PrivateNewTab.self, json, len) else { return }
        withAnimation(.easeInOut(duration: PrivateNewTabLayout.fade)) { model.apply(row) }
    }
}

/// Makes a private window's New Tab row for view `view` from a JSON `PrivateNewTab`; returns a
/// +1 retained NSView, or null if it cannot be read.
@_cdecl("noctis_ui_private_new_tab_view")
public func noctisUIPrivateNewTabView(_ view: UInt64, _ json: UnsafePointer<UInt8>?, _ len: Int) -> UnsafeMutableRawPointer? {
    guard let row = decode(PrivateNewTab.self, json, len) else { return nil }
    let host = PrivateNewTabHostingView(viewID: view, model: PrivateNewTabModel(row: row, rust: RustBridge(view: view)))
    host.translatesAutoresizingMaskIntoConstraints = false
    return Unmanaged.passRetained(host as NSView).toOpaque()
}
