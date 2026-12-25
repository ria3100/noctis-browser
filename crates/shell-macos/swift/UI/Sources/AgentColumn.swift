// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import AppKit
import DesignSystem
import SwiftUI

private let headerHeight: CGFloat = 36
private let composerHeight: CGFloat = 88
private let sendPointSize: CGFloat = 22
/// From the composer's bottom and sides to the bottom row's buttons.
private let sendInset: CGFloat = 7
private let attachInset: CGFloat = 3

extension RustBridge {
    func chat(_ action: ChatAction) {
        send(.chat(action: action))
    }

    /// Asks for `menu` below (or, with `atTop`, over) the control framed at `frame`.
    fileprivate func chatMenu(_ menu: ChatMenu, _ frame: CGRect, atTop: Bool = false) {
        chat(.menu(menu: menu, x: frame.minX, y: atTop ? frame.minY : frame.maxY + Spacing.small))
    }
}

/// A button that opens a menu at its own place.
private struct MenuAnchor<Content: View>: View {
    let open: (CGRect) -> Void
    let content: (@escaping () -> Void) -> Content
    @State private var frame = CGRect.zero

    var body: some View {
        content { open(frame) }
            .onGeometryChange(for: CGRect.self, of: { $0.frame(in: .global) }) { frame = $0 }
    }
}

/// The bar above the conversation: which one is shown, and what to do with it.
struct ChatHeaderScreen: View {
    let model: OverlayModel<ChatHeaderSnapshot>
    let rust: RustBridge

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 0) {
                MenuAnchor(open: { rust.chatMenu(.sessions, $0) }) { open in
                    Button(action: open) {
                        HStack(spacing: Spacing.small) {
                            Text(model.snapshot.title)
                                .textRole(.body)
                                .lineLimit(1)
                            Image(systemName: "chevron.up.chevron.down")
                                .textRole(.caption)
                                .accessibilityHidden(true)
                        }
                        .foregroundStyle(model.snapshot.empty ? ColorRole.tertiaryText : ColorRole.text)
                        .materialInk()
                        .contentShape(.rect)
                    }
                    .buttonStyle(.plain)
                    .help(model.snapshot.title)
                    .accessibilityLabel(L10n.agentChatPicker)
                    .accessibilityValue(model.snapshot.title)
                }
                Spacer(minLength: Spacing.standard)
                if let label = model.snapshot.hiddenTabs {
                    menuButton(label, "eye.slash", .hiddenTabs)
                }
                menuButton(L10n.agentChatNew, "square.and.pencil", .newChat)
                menuButton(L10n.agentChatMore, "ellipsis", .more)
            }
            .padding(.leading, Spacing.standard)
            .padding(.trailing, Spacing.small)
            .frame(height: headerHeight)
            Divider()
        }
    }

    private func menuButton(_ label: String, _ symbol: String, _ menu: ChatMenu) -> some View {
        MenuAnchor(open: { rust.chatMenu(menu, $0) }) { open in
            IconButton(label, symbol: symbol, size: .toolbar, action: open)
                .materialInk()
        }
    }
}

/// The box of the message input: its fill and the row below the text, which AppKit draws over it.
struct ChatComposerScreen: View {
    let model: OverlayModel<ChatComposerSnapshot>
    let rust: RustBridge

    var body: some View {
        let snapshot = model.snapshot
        HStack(spacing: Spacing.tight) {
            if !snapshot.readOnly {
                MenuAnchor(open: { rust.chatMenu(.attach, $0, atTop: true) }) { open in
                    IconButton(L10n.agentChatAttach, symbol: "paperclip", size: .toolbar, action: open)
                        .materialInk()
                }
            }
            HStack(spacing: Spacing.small) {
                ForEach(snapshot.chips, id: \.key) { chip in
                    Button { rust.chat(.detach(key: chip.key)) } label: {
                        HStack(spacing: Spacing.small) {
                            Text(chip.title).lineLimit(1)
                            Image(systemName: "xmark").accessibilityHidden(true)
                        }
                        .textRole(.caption)
                        .materialInk()
                    }
                    .buttonStyle(.normal)
                    .fixedSize()
                    .help(chip.tooltip)
                    .accessibilityLabel(chip.tooltip)
                }
            }
            // When space runs out, the trailing tabs are cut off.
            .frame(minWidth: 0, maxWidth: .infinity, alignment: .leading)
            .clipped()
            if !snapshot.readOnly {
                sendButton
            }
        }
        .padding(.leading, attachInset)
        .padding(.trailing, sendInset)
        .padding(.bottom, sendInset - attachInset)
        .frame(height: composerHeight, alignment: .bottom)
        .surface(.field, in: RoundedRectangle.rounded(Radius.panel))
    }

    private var sendButton: some View {
        let snapshot = model.snapshot
        let label = snapshot.busy ? L10n.agentChatStop : L10n.agentChatSend
        return Button {
            if snapshot.busy, let session = snapshot.session {
                rust.chat(.stop(session: session))
            } else {
                rust.chat(.send(session: snapshot.session))
            }
        } label: {
            Image(systemName: snapshot.busy ? "stop.circle.fill" : "arrow.up.circle.fill")
                .font(.system(size: sendPointSize))
                .foregroundStyle(snapshot.busy || snapshot.hasText ? ColorRole.text : ColorRole.tertiaryText)
                .materialInk()
        }
        .buttonStyle(.plain)
        .help(snapshot.busy ? L10n.agentChatStop : L10n.agentChatSendTooltip)
        .accessibilityLabel(label)
    }
}

/// Makes the agent column's header for view `view` from a JSON `ChatHeaderSnapshot`; returns a +1
/// retained NSView, or null if the snapshot cannot be read.
@_cdecl("noctis_ui_chat_header_view")
public func noctisUIChatHeaderView(_ view: UInt64, _ json: UnsafePointer<UInt8>?, _ len: Int) -> UnsafeMutableRawPointer? {
    guard let snapshot = decode(ChatHeaderSnapshot.self, json, len) else { return nil }
    let rust = RustBridge(view: view)
    let host = SwiftScreenHost(viewID: view, model: OverlayModel(snapshot), rebuildsOnAppearance: false, apply: { model, json, len in
        if let snapshot = decode(ChatHeaderSnapshot.self, json, len) { model.snapshot = snapshot }
    }, content: { ChatHeaderScreen(model: $0, rust: rust).accessibilityPreview(debugAccessibility) })
    return Unmanaged.passRetained(host as NSView).toOpaque()
}

/// Makes the box of the message input for view `view` from a JSON `ChatComposerSnapshot`; returns
/// a +1 retained NSView, or null if the snapshot cannot be read.
@_cdecl("noctis_ui_chat_composer_view")
public func noctisUIChatComposerView(_ view: UInt64, _ json: UnsafePointer<UInt8>?, _ len: Int) -> UnsafeMutableRawPointer? {
    guard let snapshot = decode(ChatComposerSnapshot.self, json, len) else { return nil }
    let rust = RustBridge(view: view)
    let host = SwiftScreenHost(viewID: view, model: OverlayModel(snapshot), rebuildsOnAppearance: false, apply: { model, json, len in
        if let snapshot = decode(ChatComposerSnapshot.self, json, len) { model.snapshot = snapshot }
    }, content: { ChatComposerScreen(model: $0, rust: rust).accessibilityPreview(debugAccessibility) })
    return Unmanaged.passRetained(host as NSView).toOpaque()
}
