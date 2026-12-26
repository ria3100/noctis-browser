// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import AppKit
import DesignSystem
import SwiftUI

extension RustBridge {
    func newTab(_ action: NewTabAction) {
        send(.newTab(action: action))
    }
}

/// The new tab page: Rust's shortcuts and closed tabs with their icons read once, and the text in
/// the search field.
@MainActor @Observable
final class NewTabModel {
    private(set) var snapshot: NewTabSnapshot
    private(set) var shortcutIcons: [Image?] = []
    private(set) var closedIcons: [Image?] = []
    var query = ""
    let rust: RustBridge

    init(snapshot: NewTabSnapshot, rust: RustBridge) {
        self.snapshot = snapshot
        self.rust = rust
        readIcons(previous: nil)
    }

    func apply(_ snapshot: NewTabSnapshot) {
        let previous = self.snapshot
        self.snapshot = snapshot
        if previous.tab != snapshot.tab { query = "" }
        readIcons(previous: previous)
    }

    /// Opens what was typed; the field empties once it is sent.
    func submit() {
        guard !query.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return }
        rust.newTab(.search(text: query))
        query = ""
    }

    private func readIcons(previous: NewTabSnapshot?) {
        if previous?.shortcuts.map(\.icon) != snapshot.shortcuts.map(\.icon) {
            shortcutIcons = snapshot.shortcuts.map { Self.image($0.icon) }
        }
        if previous?.closed.map(\.icon) != snapshot.closed.map(\.icon) {
            closedIcons = snapshot.closed.map { Self.image($0.icon) }
        }
    }

    private static func image(_ base64: String?) -> Image? {
        guard let base64, let data = Data(base64Encoded: base64), let image = NSImage(data: data) else { return nil }
        return Image(nsImage: image)
    }
}

/// Fills the page area of a tab with nothing loaded: a large search field, then the space's
/// shortcuts and its recently closed tabs. Private windows show only the field. ⌘T leaves the
/// focus in the address bar, so nothing here takes it by itself.
struct NewTabScreen: View {
    @Bindable var model: NewTabModel

    var body: some View {
        GeometryReader { geometry in
            let width = min(Sizing.searchWidth, max(geometry.size.width - 2 * Spacing.section, 0))
            ScrollView {
                VStack(spacing: Spacing.section) {
                    search
                    if model.snapshot.hasSpace {
                        shortcuts(width: geometry.size.width - 2 * Spacing.section)
                        recentlyClosed
                    }
                }
                .frame(width: width)
                .padding(.top, max((geometry.size.height * NewTabLayout.topShare).rounded(), 2 * Spacing.section))
                .padding(.bottom, 2 * Spacing.section)
                .frame(maxWidth: .infinity)
            }
            .scrollIndicators(.automatic)
            // Another tab's page starts at the top.
            .id(model.snapshot.tab)
        }
        .surface(.page, in: .rounded(Radius.panel))
    }

    private var search: some View {
        let placeholder = L10n.windowNewTabPagePlaceholder(engine: model.snapshot.engine)
        return SearchField(placeholder, text: $model.query, clearLabel: L10n.windowSearchFieldClear, placeholder: placeholder, size: .large, onSubmit: model.submit)
    }

    /// Up to five columns, fewer when the page is narrow or there are fewer tiles.
    private func shortcuts(width: CGFloat) -> some View {
        let count = model.snapshot.shortcuts.count + (model.snapshot.canAdd ? 1 : 0)
        let fit = Int(((width + Spacing.standard) / (Sizing.tile + Spacing.standard)).rounded(.down))
        let columns = max(1, min(NewTabLayout.columns, fit, count))
        return LazyVGrid(columns: Array(repeating: GridItem(.fixed(Sizing.tile), spacing: Spacing.standard, alignment: .top), count: columns), spacing: Spacing.standard) {
            ForEach(Array(model.snapshot.shortcuts.enumerated()), id: \.offset) { index, shortcut in
                Tile(shortcut.title, image: model.shortcutIcons[safe: index] ?? nil, symbol: "globe", tooltip: shortcut.url) {
                    model.rust.newTab(.openShortcut(index: UInt32(index), url: shortcut.url))
                }
                .contextMenu {
                    Button(L10n.windowNewTabPageEditShortcutMenu) {
                        model.rust.newTab(.editShortcut(index: UInt32(index), url: shortcut.url))
                    }
                    Button(L10n.windowNewTabPageDelete) {
                        model.rust.newTab(.deleteShortcut(index: UInt32(index), url: shortcut.url))
                    }
                }
            }
            if model.snapshot.canAdd {
                Tile(L10n.windowNewTabPageAddShortcut, symbol: "plus") {
                    model.rust.newTab(.addShortcut)
                }
            }
        }
        .fixedSize()
    }

    @ViewBuilder private var recentlyClosed: some View {
        if !model.snapshot.closed.isEmpty {
            VStack(alignment: .leading, spacing: Spacing.small) {
                Text(L10n.windowNewTabPageRecentlyClosed)
                    .textRole(.caption)
                    .foregroundStyle(ColorRole.secondaryText)
                    .padding(.horizontal, Spacing.standard)
                    .accessibilityAddTraits(.isHeader)
                VStack(spacing: 0) {
                    ForEach(Array(model.snapshot.closed.enumerated()), id: \.offset) { index, tab in
                        ListRow(
                            tab.title,
                            image: model.closedIcons[safe: index] ?? nil,
                            symbol: "globe",
                            detail: tab.time,
                            label: L10n.windowNewTabPageClosedTab(title: tab.title, time: tab.time),
                            tooltip: tab.url
                        ) {
                            model.rust.newTab(.reopenClosedTab(closed: tab.closed))
                        }
                    }
                }
            }
            .padding(.top, Spacing.large)
        }
    }
}

private extension Array {
    subscript(safe index: Int) -> Element? {
        indices.contains(index) ? self[index] : nil
    }
}

enum NewTabLayout {
    /// Where the content starts, as a share of the page's height.
    static let topShare: CGFloat = 0.18
    static let columns = 5
}

/// Makes a new tab page for view `view` from a JSON `NewTabSnapshot`; returns a +1 retained
/// NSView, or null if the snapshot cannot be read.
@_cdecl("noctis_ui_new_tab_view")
public func noctisUINewTabView(_ view: UInt64, _ json: UnsafePointer<UInt8>?, _ len: Int) -> UnsafeMutableRawPointer? {
    guard let snapshot = decode(NewTabSnapshot.self, json, len) else { return nil }
    let model = NewTabModel(snapshot: snapshot, rust: RustBridge(view: view))
    let host = SwiftScreenHost(viewID: view, model: model, rebuildsOnAppearance: false, measures: false, apply: { model, json, len in
        if let snapshot = decode(NewTabSnapshot.self, json, len) { model.apply(snapshot) }
    }, content: { NewTabScreen(model: $0).accessibilityPreview(debugAccessibility) })
    return Unmanaged.passRetained(host as NSView).toOpaque()
}
