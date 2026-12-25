// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import AppKit
import DesignSystem
import NoctisUIBridge
import SwiftUI

private enum ResponsiveLayout {
    static let sizeField: CGFloat = 64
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
        // What is being typed stays until the size it stands for changes.
        if new.tab != snapshot.tab || new.revision != snapshot.revision || new.width != snapshot.width
            || new.height != snapshot.height {
            width = new.width
            height = new.height
        }
        snapshot = new
    }

    func send(_ action: ResponsiveAction) {
        rust.send(.responsive(tab: snapshot.tab, action: action))
    }

    func enterSize() {
        guard width != snapshot.width || height != snapshot.height else { return }
        send(.size(width: width, height: height))
    }
}

struct ResponsiveScreen: View {
    @ObservedObject var model: ResponsiveModel

    var body: some View {
        let snapshot = model.snapshot
        HStack(spacing: Spacing.standard) {
            Picker(selection: Binding { snapshot.device.map { Int($0) } ?? -1 } set: {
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
            } label: {
                EmptyView()
            }
            .fixedSize()
            size($model.width, label: L10n.windowResponsiveWidth)
            Text("×")
                .foregroundStyle(ColorRole.secondaryText)
                .accessibilityHidden(true)
            size($model.height, label: L10n.windowResponsiveHeight)
            IconButton(L10n.windowResponsiveRotate, symbol: "rotate.right", tooltip: L10n.windowResponsiveRotate) {
                model.send(.rotate)
            }
            Picker(selection: Binding { Int(snapshot.scale) } set: { model.send(.scale(index: UInt32($0))) }) {
                ForEach(Array(snapshot.scales.enumerated()), id: \.offset) { index, scale in
                    Text(scale).tag(index)
                }
            } label: {
                EmptyView()
            }
            .fixedSize()
            .help(L10n.windowResponsiveScale)
            .accessibilityLabel(L10n.windowResponsiveScale)
            Toggle(L10n.windowResponsiveIphoneUserAgent, isOn: Binding { snapshot.mobile } set: { _ in model.send(.mobile) })
                .toggleStyle(.checkbox)
                .fixedSize()
            Button(L10n.windowResponsiveDone) { model.send(.done) }
                .buttonStyle(.normal)
                .fixedSize()
        }
        .controlSize(.small)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    private var groups: [UInt32] {
        model.snapshot.devices.reduce(into: []) { groups, device in
            if groups.last != device.group { groups.append(device.group) }
        }
    }

    private func size(_ text: Binding<String>, label: String) -> some View {
        InputField(label, text: text, onSubmit: model.enterSize, onEndEditing: model.enterSize)
            .monospacedDigit()
            .frame(width: ResponsiveLayout.sizeField)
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
