// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import AppKit
import DesignSystem
import NoctisUIBridge
import SwiftUI

private enum ResponsiveLayout {
    static let sizeField: CGFloat = 56
    static let tightSizeField: CGFloat = 47
    /// The narrowest the device picker gets before it moves into the menu.
    static let pickerMinimum: CGFloat = 44
    static let pickerShrunkMaximum: CGFloat = 160
}

@MainActor
final class ResponsiveModel: ObservableObject {
    @Published var snapshot: ResponsiveSnapshot
    @Published var width: String
    @Published var height: String
    let rust: RustBridge

    init(_ snapshot: ResponsiveSnapshot, rust: RustBridge) {
        self.snapshot = snapshot
        width = snapshot.width
        height = snapshot.height
        self.rust = rust
    }

    func receive(_ new: ResponsiveSnapshot) {
        width = new.width
        height = new.height
        snapshot = new
    }

    func send(_ action: ResponsiveAction) {
        rust.send(.responsive(tab: snapshot.tab, action: action))
    }

    func enterSize() {
        send(.size(width: width, height: height))
    }
}

struct ResponsiveScreen: View {
    @ObservedObject var model: ResponsiveModel

    /// What moves into the "…" menu when the bar is narrow, in the order it goes.
    private enum Item: Int {
        case userAgent, scale, rotate
    }

    private enum DevicePlace {
        case natural, shrunk, inMenu
    }

    var body: some View {
        // The first row that fits: controls move into the menu, then the device picker shrinks,
        // and only where even that does not fit does the picker move into the menu too.
        ViewThatFits(in: .horizontal) {
            inset(row(folded: 0))
            inset(row(folded: 1))
            inset(row(folded: 2))
            inset(row(folded: 3))
            inset(row(folded: 3, device: .shrunk))
            inset(row(folded: 3, device: .inMenu))
            // Too narrow for the margins: what is left of the width is all there is.
            row(folded: 3, device: .inMenu)
        }
        .controlSize(.small)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    /// Keeps the row off the edges of the page.
    private func inset(_ row: some View) -> some View {
        row.padding(.horizontal, Spacing.small)
    }

    private func row(folded: Int, device: DevicePlace = .natural) -> some View {
        let shows = { (item: Item) in item.rawValue >= folded }
        let tight = device != .natural
        return HStack(spacing: tight ? Spacing.small : Spacing.standard) {
            switch device {
            case .natural:
                devicePicker.labelsHidden().fixedSize()
            case .shrunk:
                devicePicker.labelsHidden()
                    .frame(minWidth: ResponsiveLayout.pickerMinimum, idealWidth: ResponsiveLayout.pickerMinimum, maxWidth: ResponsiveLayout.pickerShrunkMaximum)
            case .inMenu:
                EmptyView()
            }
            size($model.width, label: L10n.windowResponsiveWidth, tight: tight)
            // The narrowest row has no room for the sign between the fields.
            if device != .inMenu {
                Text("×")
                    .textRole(.body)
                    .foregroundStyle(ColorRole.secondaryText)
                    .fixedSize()
                    .accessibilityHidden(true)
            }
            size($model.height, label: L10n.windowResponsiveHeight, tight: tight)
            if shows(.rotate) {
                IconButton(L10n.windowResponsiveRotate, symbol: "rotate.right", tooltip: L10n.windowResponsiveRotate) {
                    model.send(.rotate)
                }
            }
            if shows(.scale) {
                scalePicker
                    .labelsHidden()
                    .fixedSize()
                    .help(L10n.windowResponsiveScale)
            }
            if shows(.userAgent) {
                userAgent
                    .toggleStyle(.checkbox)
                    .fixedSize()
            }
            if folded > 0 {
                more(shows, device: device == .inMenu)
            }
            Button(L10n.windowResponsiveDone) { model.send(.done) }
                .buttonStyle(.normal)
                .fixedSize()
                .layoutPriority(1)
        }
    }

    private func more(_ shows: (Item) -> Bool, device: Bool) -> some View {
        Menu {
            if device {
                devicePicker
            }
            if !shows(.rotate) {
                Button(L10n.windowResponsiveRotate) { model.send(.rotate) }
            }
            if !shows(.scale) {
                scalePicker
            }
            if !shows(.userAgent) {
                userAgent
            }
        } label: {
            Image(systemName: "ellipsis")
        }
        .menuIndicator(.hidden)
        .fixedSize()
        .help(L10n.windowMore)
        .accessibilityLabel(L10n.windowMore)
    }

    private var devicePicker: some View {
        let snapshot = model.snapshot
        return Picker(selectedDevice, selection: Binding { snapshot.device.map { Int($0) } ?? -1 } set: {
            if $0 >= 0 { model.send(.device(index: UInt32($0))) }
        }) {
            ForEach(groups, id: \.self) { group in
                Section {
                    ForEach(Array(snapshot.devices.enumerated()).filter { $0.element.group == group }, id: \.offset) { index, device in
                        Text(device.label).tag(index)
                    }
                }
            }
            Section {
                Text(snapshot.custom).tag(-1).selectionDisabled()
            }
        }
    }

    /// The picker's title: the name of the current device, which the menu shows beside it.
    private var selectedDevice: String {
        let snapshot = model.snapshot
        return snapshot.device.map { Int($0) }.flatMap { snapshot.devices.indices.contains($0) ? snapshot.devices[$0].label : nil } ?? snapshot.custom
    }

    private var scalePicker: some View {
        Picker(L10n.windowResponsiveScale, selection: Binding { Int(model.snapshot.scale) } set: { model.send(.scale(index: UInt32($0))) }) {
            ForEach(Array(model.snapshot.scales.enumerated()), id: \.offset) { index, scale in
                Text(scale).tag(index)
            }
        }
    }

    private var userAgent: some View {
        Toggle(L10n.windowResponsiveIphoneUserAgent, isOn: Binding { model.snapshot.mobile } set: { _ in model.send(.mobile) })
    }

    private var groups: [UInt32] {
        model.snapshot.devices.reduce(into: []) { groups, device in
            if groups.last != device.group { groups.append(device.group) }
        }
    }

    private func size(_ text: Binding<String>, label: String, tight: Bool) -> some View {
        InputField(label, text: text, onSubmit: model.enterSize)
            .monospacedDigit()
            .frame(width: tight ? ResponsiveLayout.tightSizeField : ResponsiveLayout.sizeField)
    }
}

@_cdecl("noctis_ui_responsive_view")
public func noctisUIResponsiveView(_ view: UInt64, _ json: UnsafePointer<UInt8>?, _ len: Int) -> UnsafeMutableRawPointer? {
    guard let snapshot = decode(ResponsiveSnapshot.self, json, len) else { return nil }
    let model = ResponsiveModel(snapshot, rust: RustBridge(view: view))
    let host = SwiftScreenHost(viewID: view, model: model, rebuildsOnAppearance: false, measures: false, apply: { model, json, len in
        if let snapshot = decode(ResponsiveSnapshot.self, json, len) { model.receive(snapshot) }
    }, content: { ResponsiveScreen(model: $0).accessibilityPreview(debugAccessibility) })
    return Unmanaged.passRetained(host as NSView).toOpaque()
}
