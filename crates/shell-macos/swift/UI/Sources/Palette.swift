// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import AppKit
import DesignSystem
import SwiftUI

extension PaletteRow: Identifiable {}

extension RustBridge {
    func palette(_ action: PaletteAction) {
        send(.palette(action: action))
    }
}

/// The command palette: Rust's results, and the text and highlight the screen keeps.
@MainActor @Observable
final class PaletteModel {
    private(set) var snapshot: PaletteSnapshot
    /// Sent as it changes, so that it reaches Rust before a Return typed right after it.
    var query = "" {
        didSet {
            if query != oldValue { rust.palette(.query(text: query)) }
        }
    }
    private(set) var highlighted = 0
    let rust: RustBridge

    init(snapshot: PaletteSnapshot, rust: RustBridge) {
        self.snapshot = snapshot
        self.rust = rust
    }

    func apply(_ snapshot: PaletteSnapshot) {
        if snapshot.generation != self.snapshot.generation { highlighted = 0 }
        self.snapshot = snapshot
    }

    /// Takes the keys that move through the results or act on them.
    func command(_ selector: Selector) -> Bool {
        switch selector {
        case #selector(NSResponder.moveDown(_:)):
            move(by: 1)
        case #selector(NSResponder.moveUp(_:)):
            move(by: -1)
        case #selector(NSResponder.cancelOperation(_:)):
            rust.palette(.close)
        case #selector(NSResponder.insertNewline(_:)), #selector(NSResponder.insertNewlineIgnoringFieldEditor(_:)):
            run(highlighted)
        default:
            // Return with a modifier reaches the field as other commands.
            guard let event = NSApp.currentEvent, event.type == .keyDown, [36, 76].contains(event.keyCode) else {
                return false
            }
            run(highlighted)
        }
        return true
    }

    private func move(by step: Int) {
        let count = snapshot.rows.count
        guard count > 0 else { return }
        highlighted = (highlighted + step + count) % count
    }

    /// Runs the row at `index` with the modifiers now held. Results for text typed since are not
    /// shown yet, so then Rust runs the first of those.
    func run(_ index: Int) {
        let flags = NSApp.currentEvent?.modifierFlags ?? []
        var row: UInt64?
        if query == snapshot.query {
            guard snapshot.rows.indices.contains(index) else { return }
            row = snapshot.rows[index].id
        }
        rust.palette(.run(
            generation: snapshot.generation, row: row, query: query,
            shift: flags.contains(.shift), option: flags.contains(.option), command: flags.contains(.command)
        ))
    }
}

struct PaletteScreen: View {
    @Bindable var model: PaletteModel

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: Spacing.standard) {
                Image(systemName: model.snapshot.symbol)
                    .font(TextRole.heading.font())
                    .foregroundStyle(ColorRole.secondaryText)
                    .frame(width: PaletteLayout.icon)
                    .accessibilityLabel(L10n.windowSearch)
                TextInput(
                    text: $model.query,
                    label: L10n.windowPalettePlaceholder,
                    placeholder: L10n.windowPalettePlaceholder,
                    role: .heading,
                    onCommand: { model.command($0) }
                )
            }
            .padding(.horizontal, Spacing.large)
            .frame(height: Sizing.fieldLarge)
            if !model.snapshot.rows.isEmpty {
                VStack(spacing: 0) {
                    ForEach(Array(model.snapshot.rows.enumerated()), id: \.element.id) { index, row in
                        item(row, index: index)
                    }
                }
                .padding(.horizontal, Spacing.standard)
                .padding(.bottom, Spacing.standard)
                .environment(\.rowHover, false)
            }
            if model.snapshot.opensPages {
                Text(L10n.windowPaletteOpenHint)
                    .textRole(.caption)
                    .foregroundStyle(ColorRole.secondaryText)
                    .lineLimit(1)
                    .padding(.horizontal, Spacing.medium)
                    .frame(height: PaletteLayout.hint, alignment: .top)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .containerShape(.rounded(Radius.floatingLarge))
        .floatingGlass(.reading, in: .rounded(Radius.floatingLarge))
    }

    @ViewBuilder private func item(_ row: PaletteRow, index: Int) -> some View {
        let selected = index == model.highlighted
        if row.detail.isEmpty {
            ListRow(row.title, symbol: row.symbol, isSelected: selected) { model.run(index) }
        } else {
            ListRow(
                row.title, symbol: row.symbol, detail: row.detail,
                label: L10n.windowRowLabel(title: row.title, detail: row.detail), isSelected: selected
            ) { model.run(index) }
        }
    }
}

/// Rust sizes the panel from the same values (`window/palette/swift.rs`).
private enum PaletteLayout {
    static let icon: CGFloat = 20
    static let hint: CGFloat = 24
}

/// Makes the palette's content for view `view` from a JSON `PaletteSnapshot`; returns a +1
/// retained NSView, or null if the snapshot cannot be read.
@_cdecl("noctis_ui_palette_view")
public func noctisUIPaletteView(_ view: UInt64, _ json: UnsafePointer<UInt8>?, _ len: Int) -> UnsafeMutableRawPointer? {
    guard let snapshot = decode(PaletteSnapshot.self, json, len) else { return nil }
    let model = PaletteModel(snapshot: snapshot, rust: RustBridge(view: view))
    let host = SwiftScreenHost(viewID: view, model: model, rebuildsOnAppearance: true, measures: false, apply: { model, json, len in
        if let snapshot = decode(PaletteSnapshot.self, json, len) { model.apply(snapshot) }
    }, content: { PaletteScreen(model: $0).accessibilityPreview(debugAccessibility) })
    return Unmanaged.passRetained(host as NSView).toOpaque()
}
