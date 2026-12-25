// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import AppKit
import DesignSystem
import NoctisUIBridge
import SwiftUI

/// Added to the answer's choice while the checkbox is on (`sheet::CHECKED` in Rust).
private let checkedFlag: UInt32 = 256

enum SheetLayout {
    static let width: CGFloat = 420
    static let icon: CGFloat = 48
    /// The list is never cut shorter than this.
    static let linesMinHeight: CGFloat = 120
}

/// The state of one confirmation sheet: answered at most once.
@MainActor
final class SheetModel: ObservableObject {
    let sheet: Sheet
    let rust: RustBridge
    @Published var checked = false
    /// The list's height limit, set when the whole list does not fit in the sheet's room.
    @Published var linesLimit: CGFloat?
    /// A value for each item of the form (see `Action.answer`).
    @Published var values: [String]
    let icon: NSImage?
    private(set) var answered = false

    init(sheet: Sheet, rust: RustBridge) {
        self.sheet = sheet
        self.rust = rust
        values = sheet.items.map { item in
            switch item {
            case let .field(_, text, _, _, _, _): text
            case let .choice(_, _, selected, _): String(selected)
            case let .toggle(_, on): on ? "1" : "0"
            case .heading: ""
            }
        }
        icon = sheet.icon.flatMap { Data(base64Encoded: $0) }.flatMap { NSImage(data: $0) }
    }

    /// Answers with the button whose choice is `choice`.
    func press(_ choice: UInt32) {
        guard !answered, sheet.buttons.contains(where: { $0.choice == choice }) else { return }
        answered = true
        rust.send(.answer(request: sheet.request, choice: choice + (checked ? checkedFlag : 0), values: values))
    }
}

/// The sheet's window. Return, Enter and Esc press the buttons Rust chose for them, whatever has
/// focus (except while an input method is composing text in the field). Keys pressed before the
/// sheet could take them (it became key) are dropped, and a held-down Return, Enter or Esc presses
/// nothing, so a Return typed into the page does not answer a dialog that appears meanwhile.
/// Other keys repeat as usual in the fields.
final class SheetWindow: NSPanel {
    private let model: SheetModel
    /// When the sheet first became key; until then every key is dropped.
    private var shownAt = TimeInterval.infinity
    private let host: SwiftScreenHost<SheetModel, AnyView>

    init(model: SheetModel, host: SwiftScreenHost<SheetModel, AnyView>) {
        self.model = model
        self.host = host
        super.init(contentRect: NSRect(x: 0, y: 0, width: SheetLayout.width, height: 160), styleMask: [.titled, .fullSizeContentView], backing: .buffered, defer: false)
        titleVisibility = .hidden
        titlebarAppearsTransparent = true
        isReleasedWhenClosed = false
        let content = NSView()
        content.addSubview(host)
        NSLayoutConstraint.activate([
            host.leadingAnchor.constraint(equalTo: content.leadingAnchor),
            host.trailingAnchor.constraint(equalTo: content.trailingAnchor),
            host.topAnchor.constraint(equalTo: content.topAnchor),
            host.bottomAnchor.constraint(equalTo: content.bottomAnchor),
            host.widthAnchor.constraint(equalToConstant: SheetLayout.width),
        ])
        contentView = content
    }

    override var canBecomeKey: Bool { true }

    override func becomeKey() {
        super.becomeKey()
        if shownAt == .infinity { shownAt = ProcessInfo.processInfo.systemUptime }
    }

    override func sendEvent(_ event: NSEvent) {
        if event.type == .keyDown {
            if event.timestamp < shownAt { return }
            if (firstResponder as? NSTextView)?.hasMarkedText() == true {
                super.sendEvent(event)
                return
            }
            switch event.keyCode {
            case KeyCode.returnKey, KeyCode.enter:
                if !event.isARepeat, let button = model.sheet.keys.onReturn { model.press(button) }
                return
            case KeyCode.escape:
                if !event.isARepeat { model.press(model.sheet.keys.onEscape) }
                return
            default:
                break
            }
        }
        super.sendEvent(event)
    }

    override func cancelOperation(_ sender: Any?) {
        model.press(model.sheet.keys.onEscape)
    }

    /// Focus starts in the field Rust chose, if the sheet has fields.
    func focusField() {
        var fields: [NSTextField] = []
        Self.collectFields(in: host, into: &fields)
        let index = Int(model.sheet.focusField)
        guard index < fields.count else { return }
        initialFirstResponder = fields[index]
    }

    /// Editable fields in view order (top to bottom, as the sheet lays them out).
    private static func collectFields(in view: NSView, into fields: inout [NSTextField]) {
        if let field = view as? NSTextField, field.isEditable {
            fields.append(field)
            return
        }
        for child in view.subviews {
            collectFields(in: child, into: &fields)
        }
    }
}

private enum KeyCode {
    static let returnKey: UInt16 = 36
    static let enter: UInt16 = 76
    static let escape: UInt16 = 53
}

struct SheetScreen: View {
    @ObservedObject var model: SheetModel
    @FocusState private var focus: UInt32?

    private var sheet: Sheet { model.sheet }

    var body: some View {
        VStack(alignment: .leading, spacing: Spacing.medium) {
            HStack(alignment: .top, spacing: Spacing.medium) {
                if let icon = model.icon {
                    Image(nsImage: icon)
                        .resizable()
                        .scaledToFit()
                        .frame(width: SheetLayout.icon, height: SheetLayout.icon)
                        .accessibilityHidden(true)
                }
                Text(sheet.title)
                    .textRole(.heading, weight: .semibold)
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityAddTraits(.isHeader)
            }
            if !sheet.message.isEmpty {
                Text(sheet.message)
                    .textRole(.body)
                    .foregroundStyle(ColorRole.secondaryText)
                    .fixedSize(horizontal: false, vertical: true)
            }
            if !sheet.lines.isEmpty {
                lines
                linesCount
            }
            ForEach(Array(sheet.items.enumerated()), id: \.offset) { index, item in
                formItem(item, value: $model.values[index])
            }
            if let checkbox = sheet.checkbox {
                Toggle(checkbox, isOn: $model.checked)
                    .toggleStyle(.checkbox)
            }
            HStack(spacing: Spacing.standard) {
                Spacer(minLength: 0)
                ForEach(sheet.buttons, id: \.choice) { button in
                    Button(button.title) { model.press(button.choice) }
                        .buttonStyle(style(button))
                        .focused($focus, equals: button.choice)
                }
            }
            .padding(.top, Spacing.small)
        }
        .padding(Spacing.section)
        .frame(width: SheetLayout.width, alignment: .leading)
        .defaultFocus($focus, hasFields ? nil : sheet.keys.focus)
    }

    /// Shown whole: the list scrolls with a visible scroll bar, and fades where more follows.
    private var lines: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: Spacing.small) {
                ForEach(Array(sheet.lines.enumerated()), id: \.offset) { _, line in
                    Text(line)
                        .textRole(.body)
                        .monospaced(sheet.code)
                        .textSelection(.enabled)
                        .fixedSize(horizontal: false, vertical: true)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
            }
            .padding(Spacing.standard)
        }
        .scrollIndicators(.visible)
        .scrollIndicatorsFlash(onAppear: true)
        .fadingScrollEdges(length: Spacing.section)
        .frame(maxHeight: model.linesLimit ?? .infinity)
        .fixedSize(horizontal: false, vertical: true)
        .surface(.field, in: .rounded(Radius.row))
    }

    /// Under a list cut short: how many items it has, and that it scrolls.
    @ViewBuilder
    private var linesCount: some View {
        if model.linesLimit != nil {
            Text(L10n.windowSheetLinesCount(count: sheet.lines.count))
                .textRole(.caption)
                .foregroundStyle(ColorRole.secondaryText)
        }
    }

    /// The button Return presses looks like the default one; a destructive one never does.
    private var hasFields: Bool {
        sheet.items.contains { if case .field = $0 { true } else { false } }
    }

    @ViewBuilder
    private func formItem(_ item: SheetItem, value: Binding<String>) -> some View {
        switch item {
        case let .field(label, _, placeholder, secure, titled, autofill):
            let contentType: NSTextContentType? = switch autofill {
            case "username": .username
            case "password": .password
            default: nil
            }
            if titled {
                VStack(alignment: .leading, spacing: Spacing.small) {
                    Text(label)
                        .textRole(.body)
                        .accessibilityHidden(true)
                    InputField(label, text: value, placeholder: placeholder, secure: secure, contentType: contentType)
                }
            } else {
                InputField(label, text: value, placeholder: placeholder, secure: secure, contentType: contentType)
            }
        case let .choice(label, options, _, titled):
            let picker = Picker(label, selection: Binding { Int(value.wrappedValue) ?? 0 } set: { value.wrappedValue = String($0) }) {
                ForEach(Array(options.enumerated()), id: \.offset) { index, option in
                    Text(option).tag(index)
                }
            }
            .pickerStyle(.menu)
            .fixedSize()
            if !titled {
                picker.labelsHidden()
            } else {
                picker
            }
        case let .toggle(title, _):
            Toggle(title, isOn: Binding { value.wrappedValue == "1" } set: { value.wrappedValue = $0 ? "1" : "0" })
                .toggleStyle(.checkbox)
        case let .heading(text):
            Text(text)
                .textRole(.body, weight: .semibold)
                .accessibilityAddTraits(.isHeader)
        }
    }

    private func style(_ button: SheetButton) -> TextButtonStyle {
        if button.destructive { return .destructive }
        return sheet.keys.onReturn == button.choice ? .primary : .normal
    }
}

/// Makes the window of a confirmation sheet for view `view` from a JSON `Sheet`; returns a +1
/// retained NSWindow, or null if the sheet cannot be read.
/// The list's height limit: none if the sheet fits in its room with the list whole, else what
/// leaves the rest of the sheet in the room (not below `linesMinHeight`).
@MainActor
private func linesLimit(for sheet: Sheet) -> CGFloat? {
    guard !sheet.lines.isEmpty else { return nil }
    let room = CGFloat(sheet.room)
    let whole = sheetHeight(sheet, linesLimit: nil)
    guard whole > room else { return nil }
    // The rest of the sheet: measured with the list at its least, and the count shown.
    let rest = sheetHeight(sheet, linesLimit: 0)
    return max(SheetLayout.linesMinHeight, room - rest)
}

/// The height of `sheet` drawn on its own, which sends nothing.
@MainActor
private func sheetHeight(_ sheet: Sheet, linesLimit: CGFloat?) -> CGFloat {
    let model = SheetModel(sheet: sheet, rust: RustBridge(view: 0))
    model.linesLimit = linesLimit
    let controller = NSHostingController(rootView: SheetScreen(model: model))
    return controller.sizeThatFits(in: CGSize(width: SheetLayout.width, height: .greatestFiniteMagnitude)).height
}

@_cdecl("noctis_ui_sheet_window")
public func noctisUISheetWindow(_ view: UInt64, _ json: UnsafePointer<UInt8>?, _ len: Int) -> UnsafeMutableRawPointer? {
    guard let sheet = decode(Sheet.self, json, len) else { return nil }
    let model = SheetModel(sheet: sheet, rust: RustBridge(view: view))
    model.linesLimit = linesLimit(for: sheet)
    let host = SwiftScreenHost(viewID: view, model: model, rebuildsOnAppearance: false, apply: { _, _, _ in }, content: {
        AnyView(SheetScreen(model: $0).accessibilityPreview(debugAccessibility))
    })
    let window = SheetWindow(model: model, host: host)
    window.setContentSize(host.fittingSize)
    window.layoutIfNeeded()
    window.focusField()
    return Unmanaged.passRetained(window as NSWindow).toOpaque()
}
