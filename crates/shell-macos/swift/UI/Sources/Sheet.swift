// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import AppKit
import DesignSystem
import NoctisUIBridge
import SwiftUI

/// Added to the answer's choice while the checkbox is on (`sheet::CHECKED` in Rust).
private let checkedFlag: UInt32 = 256
/// The confirming button's choice (`sheet::CONFIRM` in Rust).
private let confirmChoice: UInt32 = 1

enum SheetLayout {
    static let width: CGFloat = 420
    /// A form with its labels in a column.
    static let columnsWidth: CGFloat = 480
    /// The least width of the label column, which widens to fit its longest label.
    static let labelColumn: CGFloat = 110

    @MainActor
    static func labelColumn(_ sheet: Sheet) -> CGFloat {
        let font = NSFont.systemFont(ofSize: NSFont.systemFontSize)
        let widths = sheet.items.map { item -> CGFloat in
            let label: String? = switch item {
            case let .field(label, _, _, _, true, _, _, _): label
            case let .choice(label, _, _, true, _, _): label
            case let .text(label, _): label
            default: nil
            }
            return label.map { ceil(($0 as NSString).size(withAttributes: [.font: font]).width) + Spacing.small } ?? 0
        }
        return max(labelColumn, widths.max() ?? 0)
    }
    /// Lines a note up with the radio buttons' titles.
    static let radioIndent: CGFloat = 20

    @MainActor
    static func width(_ sheet: Sheet) -> CGFloat {
        sheet.columns ? columnsWidth + labelColumn(sheet) - labelColumn : width
    }
    static let icon: CGFloat = 48
    /// The list or the message is never cut shorter than this.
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
    /// The same for the message of a sheet with no list.
    @Published var messageLimit: CGFloat?
    /// A value for each item of the form (see `Action.answer`).
    @Published var values: [String]
    /// How Rust says a checked form looks now.
    @Published var state: SheetState?
    /// The fields' errors, by item.
    var errors: [Int: String] {
        Dictionary((state?.errors ?? []).map { (Int($0.item), $0.value) }, uniquingKeysWith: { first, _ in first })
    }
    let icon: NSImage?
    private(set) var answered = false
    /// Set by the sheet's window, which follows a new state's height and focus.
    var follow: ((SheetState) -> Void)?

    init(sheet: Sheet, rust: RustBridge) {
        self.sheet = sheet
        self.rust = rust
        values = sheet.items.map { item in
            switch item {
            case let .field(_, text, _, _, _, _, _, _): text
            case let .choice(_, _, selected, _, _, _): String(selected)
            case let .toggle(_, on): on ? "1" : "0"
            case .heading, .text: ""
            case let .radios(_, groups, follows, _):
                String(groups[Self.group(groups, follows, sheet.items)].selected)
            }
        }
        icon = sheet.icon.flatMap { Data(base64Encoded: $0) }.flatMap { NSImage(data: $0) }
        if let start = sheet.live { receive(start) }
    }

    /// The group shown before any choice changes.
    private static func group(_ groups: [SheetRadioGroup], _ follows: UInt32?, _ items: [SheetItem]) -> Int {
        guard let follows, items.indices.contains(Int(follows)),
              case let .choice(_, _, selected, _, _, _) = items[Int(follows)]
        else { return 0 }
        return min(Int(selected), groups.count - 1)
    }

    /// The group the choice at item `follows` shows.
    func radioGroup(_ groups: [SheetRadioGroup], _ follows: UInt32?) -> SheetRadioGroup {
        let index = follows.flatMap { values.indices.contains(Int($0)) ? Int(values[Int($0)]) : nil } ?? 0
        return groups[min(max(index, 0), groups.count - 1)]
    }

    /// Takes the form's new state.
    func receive(_ new: SheetState) {
        for filled in new.set where values.indices.contains(Int(filled.item)) {
            values[Int(filled.item)] = filled.value
        }
        state = new
    }

    /// The user changed item `index`.
    func change(_ index: Int, to value: String) {
        guard values.indices.contains(index), values[index] != value else { return }
        values[index] = value
        if sheet.live != nil {
            rust.send(.sheetChanged(request: sheet.request, values: values, edited: UInt32(index)))
        }
    }

    func isHidden(_ index: Int) -> Bool {
        state?.hidden.contains(UInt32(index)) ?? false
    }

    /// The number, among the fields shown, of item `item`.
    func fieldNumber(of item: Int) -> Int {
        sheet.items.indices.prefix(item).filter { index in
            if case .field = sheet.items[index] { !isHidden(index) } else { false }
        }.count
    }

    /// Answers with the button whose choice is `choice`.
    func press(_ choice: UInt32) {
        guard !answered, sheet.buttons.contains(where: { $0.choice == choice }), canPress(choice) else { return }
        answered = true
        rust.send(.answer(request: sheet.request, choice: choice + (checked ? checkedFlag : 0), values: values))
    }

    /// Confirming needs every required field filled in.
    func canPress(_ choice: UInt32) -> Bool {
        guard choice == confirmChoice else { return true }
        if state?.canConfirm == false { return false }
        return zip(sheet.items, values).allSatisfy { item, value in
            if case .field(_, _, _, _, _, _, _, true) = item {
                return !value.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            }
            return true
        }
    }

    func isEnabled(_ item: SheetItem) -> Bool {
        guard case let .choice(_, _, _, _, _, condition?) = item else { return true }
        let index = Int(condition.item)
        guard values.indices.contains(index), let selected = UInt32(values[index]) else { return true }
        return condition.selected.contains(selected)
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
        super.init(contentRect: NSRect(x: 0, y: 0, width: SheetLayout.width(model.sheet), height: 160), styleMask: [.titled, .fullSizeContentView], backing: .buffered, defer: false)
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
            host.widthAnchor.constraint(equalToConstant: SheetLayout.width(model.sheet)),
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
                // In a field of several lines, Return starts a line and ⌘Return answers.
                if (firstResponder as? NSTextView)?.delegate is TextAreaField, !event.modifierFlags.contains(.command) {
                    break
                }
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
        guard let field = field(Int(model.sheet.focusField)) else { return }
        initialFirstResponder = field
    }

    /// Takes the height of the form as it is now, then moves focus where the state says.
    func follow(_ state: SheetState) {
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            let height = sheetHeight(model: self.model)
            if abs(height - self.frame.height) > 0.5 {
                self.host.needsLayout = true
                self.setContentSize(NSSize(width: SheetLayout.width(self.model.sheet), height: height))
                self.layoutIfNeeded()
            }
            if let item = state.focus, let field = self.field(self.model.fieldNumber(of: Int(item))) {
                self.makeFirstResponder(field)
            }
        }
    }

    private func field(_ number: Int) -> NSTextField? {
        var fields: [NSTextField] = []
        Self.collectFields(in: host, into: &fields)
        return fields.indices.contains(number) ? fields[number] : nil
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

/// A system radio button, which SwiftUI's picker cannot disable one at a time.
private struct RadioButton: NSViewRepresentable {
    let title: String
    let selected: Bool
    let choose: () -> Void
    @Environment(\.isEnabled) private var enabled

    func makeNSView(context: Context) -> NSButton {
        NSButton(radioButtonWithTitle: title, target: context.coordinator, action: #selector(Coordinator.chosen))
    }

    func updateNSView(_ button: NSButton, context: Context) {
        context.coordinator.choose = choose
        button.title = title
        button.state = selected ? .on : .off
        button.isEnabled = enabled
    }

    func makeCoordinator() -> Coordinator { Coordinator(choose: choose) }

    final class Coordinator: NSObject {
        var choose: () -> Void

        init(choose: @escaping () -> Void) { self.choose = choose }

        @MainActor @objc func chosen() { choose() }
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
                message
            }
            if !sheet.lines.isEmpty {
                lines
                linesCount
            }
            ForEach(rows, id: \.first) { row in
                formRow(row)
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
                        .disabled(!model.canPress(button.choice))
                }
            }
            .padding(.top, Spacing.small)
        }
        .padding(Spacing.section)
        .frame(width: SheetLayout.width(sheet), alignment: .leading)
        .defaultFocus($focus, hasFields ? nil : sheet.keys.focus)
    }

    @ViewBuilder
    private var message: some View {
        let text = Text(sheet.message)
            .textRole(.body)
            .foregroundStyle(ColorRole.secondaryText)
            .fixedSize(horizontal: false, vertical: true)
        if let limit = model.messageLimit {
            ScrollView {
                text.frame(maxWidth: .infinity, alignment: .leading)
            }
            .scrollIndicators(.visible)
            .scrollIndicatorsFlash(onAppear: true)
            .fadingScrollEdges(length: Spacing.section)
            .frame(height: limit)
        } else {
            text
        }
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

    /// The items' indices, row by row.
    private var rows: [[Int]] {
        var rows: [[Int]] = []
        for (index, item) in sheet.items.enumerated() {
            if model.isHidden(index) { continue }
            if case .choice(_, _, _, _, true, _) = item, !rows.isEmpty {
                rows[rows.count - 1].append(index)
            } else {
                rows.append([index])
            }
        }
        return rows
    }

    /// An item's label when it has a column of its own.
    private func columnLabel(_ item: SheetItem) -> String? {
        guard sheet.columns else { return nil }
        switch item {
        case let .field(label, _, _, _, true, _, _, _): return label
        case let .choice(label, _, _, true, _, _): return label
        case let .text(label, _): return label
        default: return nil
        }
    }

    @ViewBuilder
    private func formRow(_ row: [Int]) -> some View {
        let controls = ForEach(row, id: \.self) { index in
            formItem(index, value: Binding { model.values[index] } set: { model.change(index, to: $0) })
                .disabled(!model.isEnabled(sheet.items[index]))
        }
        if let first = row.first, let label = columnLabel(sheet.items[first]) {
            HStack(alignment: .firstTextBaseline, spacing: Spacing.standard) {
                Text(label)
                    .textRole(.body)
                    .multilineTextAlignment(.trailing)
                    .frame(width: SheetLayout.labelColumn(sheet), alignment: .trailing)
                    .accessibilityHidden(true)
                HStack(spacing: Spacing.standard) { controls }
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
        } else if row.count > 1 {
            HStack(spacing: Spacing.standard) { controls }
        } else {
            controls
        }
    }

    @ViewBuilder
    private func formItem(_ index: Int, value: Binding<String>) -> some View {
        switch sheet.items[index] {
        case let .field(label, _, placeholder, secure, titled, autofill, multiline, _):
            let contentType: NSTextContentType? = switch autofill {
            case "username": .username
            case "password": .password
            default: nil
            }
            if multiline {
                VStack(alignment: .leading, spacing: Spacing.small) {
                    if titled, !sheet.columns {
                        Text(label)
                            .textRole(.body)
                            .accessibilityHidden(true)
                    }
                    TextArea(label, text: value, placeholder: placeholder)
                }
            } else if titled, !sheet.columns {
                VStack(alignment: .leading, spacing: Spacing.small) {
                    Text(label)
                        .textRole(.body)
                        .accessibilityHidden(true)
                    InputField(label, text: value, placeholder: placeholder, secure: secure, contentType: contentType)
                }
            } else {
                HStack(alignment: .top, spacing: Spacing.standard) {
                    InputField(label, text: value, placeholder: placeholder, secure: secure, contentType: contentType, error: model.errors[index])
                    if !sheet.helps.isEmpty {
                        let help = sheet.helps.first { $0.item == UInt32(index) }
                        HelpButton(Help(label: help?.label ?? "", text: help?.text ?? ""))
                            .frame(height: Sizing.field)
                            .opacity(help == nil ? 0 : 1)
                            .disabled(help == nil)
                            .accessibilityHidden(help == nil)
                    }
                }
            }
        case let .choice(label, options, _, titled, _, _):
            let picker = Picker(label, selection: Binding { Int(value.wrappedValue) ?? 0 } set: { value.wrappedValue = String($0) }) {
                ForEach(Array(options.enumerated()), id: \.offset) { index, option in
                    Text(menuTitle(option)).tag(index)
                }
            }
            .pickerStyle(.menu)
            .fixedSize()
            if !titled || sheet.columns {
                picker.labelsHidden()
            } else {
                picker
            }
        case let .toggle(title, _):
            Toggle(title, isOn: Binding { value.wrappedValue == "1" } set: { value.wrappedValue = $0 ? "1" : "0" })
                .toggleStyle(.checkbox)
        case let .radios(label, groups, follows, note):
            radios(label, model.radioGroup(groups, follows), note: note, value: value)
        case let .text(_, text):
            Text(text)
                .textRole(.body)
                .lineLimit(1)
        case let .heading(text):
            Text(text)
                .textRole(.body, weight: .semibold)
                .accessibilityAddTraits(.isHeader)
        }
    }

    private func radios(_ label: String, _ group: SheetRadioGroup, note: String, value: Binding<String>) -> some View {
        VStack(alignment: .leading, spacing: Spacing.standard) {
            ForEach(Array(group.options.enumerated()), id: \.offset) { index, option in
                RadioButton(title: option.title, selected: value.wrappedValue == String(index)) {
                    value.wrappedValue = String(index)
                }
                // Its own size: an AppKit button would otherwise take all the height offered.
                .fixedSize()
                .disabled(!option.enabled)
            }
            Text(note)
                .textRole(.caption)
                .foregroundStyle(ColorRole.secondaryText)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.leading, SheetLayout.radioIndent)
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(label)
        // A button disabled in the group now shown is not left chosen.
        .onChange(of: group.options.map(\.enabled), initial: false) {
            if let chosen = Int(value.wrappedValue), group.options.indices.contains(chosen), !group.options[chosen].enabled {
                value.wrappedValue = String(group.selected)
            }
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

/// The message's height if a sheet with no list does not fit in its room with the message whole.
@MainActor
private func messageLimit(for sheet: Sheet) -> CGFloat? {
    guard sheet.lines.isEmpty, !sheet.message.isEmpty else { return nil }
    let room = CGFloat(sheet.room)
    guard sheetHeight(sheet, linesLimit: nil) > room else { return nil }
    let rest = sheetHeight(sheet, linesLimit: nil, messageLimit: 0)
    return max(SheetLayout.linesMinHeight, room - rest)
}

/// The height of `sheet` drawn on its own, which sends nothing.
@MainActor
private func sheetHeight(_ sheet: Sheet, linesLimit: CGFloat?, messageLimit: CGFloat? = nil) -> CGFloat {
    let model = SheetModel(sheet: sheet, rust: RustBridge(view: 0))
    model.linesLimit = linesLimit
    model.messageLimit = messageLimit
    return sheetHeight(model: model)
}

@MainActor
private func sheetHeight(model: SheetModel) -> CGFloat {
    let controller = NSHostingController(rootView: SheetScreen(model: model))
    return controller.sizeThatFits(in: CGSize(width: SheetLayout.width(model.sheet), height: .greatestFiniteMagnitude)).height
}

@_cdecl("noctis_ui_sheet_window")
public func noctisUISheetWindow(_ view: UInt64, _ json: UnsafePointer<UInt8>?, _ len: Int) -> UnsafeMutableRawPointer? {
    guard let sheet = decode(Sheet.self, json, len) else { return nil }
    let model = SheetModel(sheet: sheet, rust: RustBridge(view: view))
    model.linesLimit = linesLimit(for: sheet)
    model.messageLimit = messageLimit(for: sheet)
    let host = SwiftScreenHost(viewID: view, model: model, rebuildsOnAppearance: false, apply: { model, json, len in
        guard let state = decode(SheetState.self, json, len) else { return }
        model.receive(state)
        model.follow?(state)
    }, content: {
        AnyView(SheetScreen(model: $0).accessibilityPreview(debugAccessibility))
    })
    let window = SheetWindow(model: model, host: host)
    model.follow = { [weak window] state in window?.follow(state) }
    window.setContentSize(host.fittingSize)
    window.layoutIfNeeded()
    window.focusField()
    return Unmanaged.passRetained(window as NSWindow).toOpaque()
}
