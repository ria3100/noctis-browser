// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import AppKit
import DesignSystem
import NoctisUIBridge
import SwiftUI

extension RustBridge {
    func toolbar(_ action: ToolbarAction) {
        send(.toolbar(action: action))
    }
}

private enum ToolbarLayout {
    /// Side of a button and of its hover square.
    static let button: CGFloat = 29
    /// Leaves room so the hover square does not clip.
    static let height: CGFloat = 33
    static let symbolSize: CGFloat = 13
    static let iconSize: CGFloat = 16
    /// AppKit's disabled image buttons.
    static let disabledOpacity: Double = 0.5
}

@MainActor @Observable
final class ToolbarModel {
    private(set) var row: ToolbarButtons
    /// Images decoded from the buttons' `icon`, by that text.
    private(set) var icons: [String: NSImage] = [:]
    let rust: RustBridge

    init(row: ToolbarButtons, rust: RustBridge) {
        self.row = row
        self.rust = rust
        apply(row)
    }

    var shown: [ToolbarButton] {
        row.buttons.filter { !$0.hidden }
    }

    func apply(_ row: ToolbarButtons) {
        var icons: [String: NSImage] = [:]
        for case let icon? in row.buttons.map(\.icon) {
            if let image = self.icons[icon] ?? Data(base64Encoded: icon).flatMap(NSImage.init(data:)) {
                icons[icon] = image
            }
        }
        self.icons = icons
        self.row = row
    }

    func space(after button: ToolbarButton) -> CGFloat {
        button.spaceAfter ?? row.spacing
    }

    /// Sends a click on `button` with where it is in the row.
    func press(_ button: ToolbarButton) {
        var x: CGFloat = 0
        for shown in shown {
            if shown.id == button.id { break }
            x += ToolbarLayout.button + space(after: shown)
        }
        rust.toolbar(.press(id: button.id, x: x, width: ToolbarLayout.button))
    }
}

struct ToolbarView: View {
    let model: ToolbarModel

    var body: some View {
        let shown = model.shown
        HStack(spacing: 0) {
            ForEach(Array(shown.enumerated()), id: \.element.id) { index, button in
                Button { model.press(button) } label: {
                    if let icon = button.icon, let image = model.icons[icon] {
                        Image(nsImage: image)
                            .resizable()
                            .frame(width: ToolbarLayout.iconSize, height: ToolbarLayout.iconSize)
                    } else if let symbol = button.symbol {
                        Image(systemName: symbol)
                            .font(.system(size: ToolbarLayout.symbolSize))
                    }
                }
                .buttonStyle(ToolbarButtonStyle(isOn: button.on, tints: button.icon == nil))
                .disabled(!button.enabled)
                .help(button.tooltip)
                .accessibilityLabel(button.label)
                .accessibilityAddTraits(button.on ? .isSelected : [])
                if index < shown.count - 1 {
                    Color.clear.frame(width: model.space(after: button), height: 1)
                }
            }
        }
        .frame(height: ToolbarLayout.height)
        .fixedSize()
        // Rust sizes the row; the buttons start at its leading edge.
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// The look of AppKit's toolbar icon buttons: the hover fill under the pointer, the selected fill
/// while pressed or on, the text color while hovered or on.
private struct ToolbarButtonStyle: ButtonStyle {
    let isOn: Bool
    let tints: Bool

    func makeBody(configuration: Configuration) -> some View {
        ToolbarButtonBody(isOn: isOn, tints: tints, configuration: configuration)
    }
}

private struct ToolbarButtonBody: View {
    let isOn: Bool
    let tints: Bool
    let configuration: ButtonStyleConfiguration
    @State private var hovered = false
    @Environment(\.isEnabled) private var enabled
    @Environment(\.isFocused) private var focused
    @Environment(\.selectedFillHasEdge) private var hasEdge

    var body: some View {
        let shape = RoundedRectangle.rounded(Radius.button)
        let hovered = hovered && enabled
        let pressed = configuration.isPressed
        configuration.label
            .foregroundStyle(tints && (hovered || isOn) ? ColorRole.text : ColorRole.secondaryText)
            .opacity(enabled ? 1 : ToolbarLayout.disabledOpacity)
            .frame(width: ToolbarLayout.button, height: ToolbarLayout.button)
            .background {
                if isOn || pressed {
                    ZStack {
                        shape.fill(Fill.selected).selectedEdge(in: shape)
                        if isOn && (pressed || hovered) && !hasEdge { shape.fill(Fill.hover) }
                    }
                } else if hovered {
                    shape.fill(Fill.hover)
                }
            }
            .contentShape(shape)
            .overlay {
                // Inside the shape, so the titlebar does not clip it.
                if focused {
                    shape.strokeBorder(ColorRole.focusRing, lineWidth: Sizing.focusRing)
                }
            }
            .onHover { self.hovered = $0 }
            .focusEffectDisabled()
    }
}

final class ToolbarHostingView: NSHostingView<ToolbarView>, SnapshotReceiver {
    let viewID: UInt64
    let model: ToolbarModel

    init(viewID: UInt64, model: ToolbarModel) {
        self.viewID = viewID
        self.model = model
        super.init(rootView: ToolbarView(model: model))
        sizingOptions = [.intrinsicContentSize]
    }

    @available(*, unavailable)
    required init(rootView: ToolbarView) { fatalError() }

    @available(*, unavailable)
    required init?(coder: NSCoder) { nil }

    isolated deinit {
        noctis_ui_view_closed(viewID)
    }

    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    /// Lives in the titlebar; a click presses a button rather than moving the window.
    override var mouseDownCanMoveWindow: Bool { false }

    func receive(_ json: UnsafePointer<UInt8>?, _ len: Int) {
        guard let row = decode(ToolbarButtons.self, json, len) else { return }
        model.apply(row)
    }
}

/// Makes a row of toolbar buttons for view `view` from a JSON `ToolbarButtons`; returns a +1
/// retained NSView, or null if it cannot be read.
@_cdecl("noctis_ui_toolbar_view")
public func noctisUIToolbarView(_ view: UInt64, _ json: UnsafePointer<UInt8>?, _ len: Int) -> UnsafeMutableRawPointer? {
    guard let row = decode(ToolbarButtons.self, json, len) else { return nil }
    let host = ToolbarHostingView(viewID: view, model: ToolbarModel(row: row, rust: RustBridge(view: view)))
    host.translatesAutoresizingMaskIntoConstraints = false
    return Unmanaged.passRetained(host as NSView).toOpaque()
}

// MARK: - Address bar

private enum AddressLayout {
    /// From the plate's edges to the lock and to the last button.
    static let inset: CGFloat = Spacing.small
    /// From the leading edge to the text without the lock.
    static let padding: CGFloat = Spacing.standard
    /// Between the lock, the text and the buttons, and between buttons.
    static let gap: CGFloat = Spacing.small
    static let symbolSize: CGFloat = 13
}

@MainActor @Observable
final class AddressBarModel {
    private(set) var bar: AddressBar
    let rust: RustBridge
    /// Where each icon was last laid out, by ID, in the bar's coordinates (top-left origin).
    var frames: [String: CGRect] = [:]

    init(bar: AddressBar, rust: RustBridge) {
        self.bar = bar
        self.rust = rust
    }

    func apply(_ bar: AddressBar) {
        self.bar = bar
        let ids = Set(currentIDs)
        frames = frames.filter { ids.contains($0.key) }
    }

    /// The icons shown now.
    var currentIDs: [String] {
        (bar.security.map { [$0.id] } ?? []) + bar.buttons.map(\.id)
    }

    func press(_ icon: AddressIcon) {
        let frame = frames[icon.id] ?? .zero
        rust.toolbar(.press(id: icon.id, x: frame.minX, width: frame.width))
    }
}

struct AddressBarView: View {
    let model: AddressBarModel
    let field: NSView

    var body: some View {
        HStack(spacing: 0) {
            if let lock = model.bar.security {
                AddressIconButton(icon: lock, model: model)
                    .padding(.leading, AddressLayout.inset)
                    .padding(.trailing, AddressLayout.gap)
            } else {
                Color.clear.frame(width: AddressLayout.padding, height: 1)
            }
            EmbeddedField(field: field)
            Color.clear.frame(width: AddressLayout.gap, height: 1)
            HStack(spacing: AddressLayout.gap) {
                ForEach(model.bar.buttons, id: \.id) { icon in
                    AddressIconButton(icon: icon, model: model)
                }
            }
            .padding(.trailing, AddressLayout.inset)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .coordinateSpace(.named(addressSpace))
    }
}

/// The address bar's coordinate space, for the icons' frames.
private let addressSpace = "address"

private struct AddressIconButton: View {
    let icon: AddressIcon
    let model: AddressBarModel

    var body: some View {
        Button { model.press(icon) } label: {
            Image(systemName: icon.symbol)
                .font(.system(size: AddressLayout.symbolSize))
                .foregroundStyle(tint)
        }
        .buttonStyle(AddressIconStyle())
        .help(icon.tooltip)
        .accessibilityLabel(icon.label)
        .onGeometryChange(for: CGRect.self) { $0.frame(in: .named(addressSpace)) } action: { frame in
            model.frames[icon.id] = frame
        }
    }

    private var tint: Color {
        switch icon.tint {
        case .secondary: ColorRole.secondaryText
        case .text: ColorRole.text
        case .accent: Color.accentColor
        case .yellow: Color(nsColor: .systemYellow)
        case .warning: ColorRole.warning
        }
    }
}

/// AppKit's borderless image buttons: darker while pressed.
private struct AddressIconStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .opacity(configuration.isPressed ? 0.6 : 1)
            .contentShape(Rectangle())
    }
}

/// The address bar's AppKit text field, which keeps its own editing, selection and drawing.
private struct EmbeddedField: NSViewRepresentable {
    let field: NSView

    func makeNSView(context: Context) -> NSView { field }

    func updateNSView(_ view: NSView, context: Context) {}

    func sizeThatFits(_ proposal: ProposedViewSize, nsView: NSView, context: Context) -> CGSize? {
        CGSize(width: proposal.width ?? nsView.intrinsicContentSize.width, height: nsView.intrinsicContentSize.height)
    }
}

final class AddressBarHostingView: NSHostingView<AddressBarView>, SnapshotReceiver {
    let viewID: UInt64
    let model: AddressBarModel
    let field: NSView

    init(viewID: UInt64, model: AddressBarModel, field: NSView) {
        self.viewID = viewID
        self.model = model
        self.field = field
        super.init(rootView: AddressBarView(model: model, field: field))
        sizingOptions = []
    }

    @available(*, unavailable)
    required init(rootView: AddressBarView) { fatalError() }

    @available(*, unavailable)
    required init?(coder: NSCoder) { nil }

    isolated deinit {
        noctis_ui_view_closed(viewID)
    }

    override var mouseDownCanMoveWindow: Bool { false }

    /// Clicks in the empty space around the text, above or below it, go to the field, so the
    /// whole plate is clickable; the lock and the buttons keep theirs.
    override func hitTest(_ point: NSPoint) -> NSView? {
        let hit = super.hitTest(point)
        if let hit, hit === field || hit.isDescendant(of: field) {
            return hit
        }
        guard let superview else { return hit }
        let local = convert(point, from: superview)
        guard bounds.contains(local) else { return hit }
        let text = field.convert(field.bounds, to: self)
        let icons = model.currentIDs.compactMap { model.frames[$0] }.map { frame in
            CGRect(x: frame.minX, y: isFlipped ? frame.minY : bounds.height - frame.maxY, width: frame.width, height: frame.height)
        }
        if icons.contains(where: { $0.insetBy(dx: -AddressLayout.gap / 2, dy: -bounds.height).contains(local) }) {
            return hit
        }
        return local.x <= text.maxX + AddressLayout.gap ? field : hit
    }

    func receive(_ json: UnsafePointer<UInt8>?, _ len: Int) {
        guard let bar = decode(AddressBar.self, json, len) else { return }
        model.apply(bar)
    }
}

/// Makes the address bar's content for view `view` from a JSON `AddressBar`, around `field`
/// (an NSTextField, retained here); returns a +1 retained NSView, or null if it cannot be read.
@_cdecl("noctis_ui_address_bar_view")
public func noctisUIAddressBarView(
    _ view: UInt64, _ json: UnsafePointer<UInt8>?, _ len: Int, _ field: UnsafeMutableRawPointer?
) -> UnsafeMutableRawPointer? {
    guard let field, let bar = decode(AddressBar.self, json, len) else { return nil }
    let fieldView = Unmanaged<NSView>.fromOpaque(field).takeUnretainedValue()
    let host = AddressBarHostingView(viewID: view, model: AddressBarModel(bar: bar, rust: RustBridge(view: view)), field: fieldView)
    return Unmanaged.passRetained(host as NSView).toOpaque()
}
