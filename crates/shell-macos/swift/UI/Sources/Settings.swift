// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import AppKit
import DesignSystem
import Observation
import SwiftUI

/// The settings screen's state: Rust's snapshot, and what only the screen knows (the search, the
/// row to highlight).
@Observable
final class SettingsModel {
    var snapshot: SettingsSnapshot
    var query = ""
    /// The row or section to scroll to next (an id from `SettingsItem` or `SettingsSection`).
    var scrollTarget: String?
    /// The row highlighted after search or a link opened it.
    var highlighted: String?
    /// Whether Privacy lists each filter list's status.
    var filterListDetailsShown = false
    /// The key of the space whose `NOCTIS_CONNECT_SPACE` line is shown, or nil for the default
    /// one; choosing one changes no setting.
    var connectTarget: String?
    var siteOrder = SiteOrder.site
    var siteOrderReversed = false
    let rust: RustBridge
    private var lastReveal: UInt64?
    private var opening: UInt64?

    init(snapshot: SettingsSnapshot, rust: RustBridge) {
        self.snapshot = snapshot
        self.rust = rust
        apply(snapshot)
    }

    func apply(_ snapshot: SettingsSnapshot) {
        self.snapshot = snapshot
        // Asked for again: what only this screen knows starts over, as on a new screen.
        if snapshot.opening != opening {
            opening = snapshot.opening
            query = ""
            connectTarget = nil
        }
        // A chosen space that is gone stays gone: the line goes back to the default one.
        if let chosen = connectTarget, !snapshot.agent.connectTargets.contains(where: { $0.key == chosen }) {
            connectTarget = nil
        }
        if let reveal = snapshot.reveal, reveal.nonce != lastReveal {
            lastReveal = reveal.nonce
            query = ""
            scrollTarget = SettingsSection.anchor(reveal.section)
        }
    }

    func select(_ pane: SettingsPane) {
        query = ""
        snapshot.pane = pane
        rust.send(.selectSettingsPane(pane: pane))
    }

    /// Opens a search result: its pane, scrolled to the row, which is highlighted briefly.
    func open(_ item: SettingsItem) {
        select(item.pane)
        scrollTarget = item.id
        highlighted = item.id
    }

    func close() {
        rust.send(.closeSettings)
    }
}

/// One row of a pane, described once for showing it and for finding it.
struct SettingsItem: Identifiable {
    let id: String
    let pane: SettingsPane
    let heading: String
    let title: String
    var description: String?
    var help: String?
    /// The choices of a popup, which search also matches.
    var choices: [String] = []
    /// A row of a list whose control shows on hover or focus.
    var reveals = false
    let control: AnyView
    /// Full-width content under the row (a `ChoiceGrid`).
    var detail: AnyView?

    init(
        _ key: String,
        in section: SettingsSectionKey,
        title: String,
        description: String? = nil,
        help: String? = nil,
        choices: [String] = [],
        reveals: Bool = false,
        @ViewBuilder control: () -> some View
    ) {
        id = "\(section.pane)/\(section.id)/\(key)"
        pane = section.pane
        heading = section.heading ?? section.pane.title
        self.title = title
        self.description = description
        self.help = help
        self.choices = choices
        self.reveals = reveals
        self.control = AnyView(control())
    }

    func with(detail: some View) -> SettingsItem {
        var item = self
        item.detail = AnyView(detail)
        return item
    }

    var helpButton: Help? {
        help.map { Help(label: L10n.settingsHelpLabel(setting: title), text: $0) }
    }

    func matches(_ query: String) -> Bool {
        let text = ([pane.title, heading, title, description ?? "", help ?? ""] + choices)
            .joined(separator: "\n")
            .lowercased()
        return query.lowercased().split(whereSeparator: \.isWhitespace).allSatisfy { text.contains($0) }
    }
}

/// What a section's rows need to know about it.
struct SettingsSectionKey {
    let pane: SettingsPane
    let id: String
    /// None for a pane's first section when it needs no heading.
    let heading: String?
}

struct SettingsSection: Identifiable {
    let key: SettingsSectionKey
    var description: String?
    var icon: Image?
    let items: [SettingsItem]

    init(key: SettingsSectionKey, description: String? = nil, icon: Image? = nil, items: [SettingsItem]) {
        self.key = key
        self.description = description
        self.icon = icon
        self.items = items
    }

    var id: String { Self.anchor(key.id) }

    /// The scroll id of section `id` of the shown pane (`noctis://settings/<pane>#<id>`).
    static func anchor(_ id: String) -> String { "section/\(id)" }
}

extension SettingsPane {
    /// In the order of the category column.
    static let all: [SettingsPane] = [
        .general, .appearance, .tabs, .browsing, .terminal, .agent, .privacy, .extensions, .sitePermissions,
    ]

    var title: String {
        switch self {
        case .general: L10n.settingsPaneGeneral
        case .appearance: L10n.settingsPaneAppearance
        case .tabs: L10n.settingsPaneTabs
        case .browsing: L10n.settingsPaneBrowsing
        case .terminal: L10n.settingsPaneTerminal
        case .agent: L10n.settingsPaneAgent
        case .privacy: L10n.settingsPanePrivacy
        case .extensions: L10n.settingsPaneExtensions
        case .sitePermissions: L10n.settingsPaneSitePermissions
        }
    }

    var symbol: String {
        switch self {
        case .general: "gearshape"
        case .appearance: "paintpalette"
        case .tabs: "square.on.square"
        case .browsing: "globe"
        case .terminal: "apple.terminal"
        case .agent: "sparkles"
        case .privacy: "hand.raised"
        case .extensions: "puzzlepiece.extension"
        case .sitePermissions: "checkmark.shield"
        }
    }
}

/// Settings over the window: the categories where the sidebar is, the chosen pane where the page
/// is. Without room for both, the categories are a menu in a bar above the pane.
struct SettingsScreen: View {
    @Bindable var model: SettingsModel

    var body: some View {
        let sections = SettingsPanes.sections(model: model)
        let found = found(in: sections)
        let narrow = model.snapshot.nav.isBar
        // One layout, so the pane keeps its place when the categories move.
        let layout = narrow ? AnyLayout(VStackLayout(spacing: 0)) : AnyLayout(HStackLayout(spacing: 0))
        layout {
            switch model.snapshot.nav {
            case let .column(width):
                SettingsCategories(model: model, found: found)
                    .frame(width: width)
            case let .bar(height):
                SettingsBar(model: model, found: found)
                    .frame(height: height, alignment: .top)
            }
            SettingsPage(model: model, sections: sections, found: found, narrow: narrow)
                .surface(.page, in: .rect(cornerRadius: Radius.panel))
                .padding(.leading, narrow ? Spacing.standard : 0)
                .padding(.trailing, Spacing.standard)
                .padding(.bottom, Spacing.standard)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }

    private func found(in sections: [SettingsPane: [SettingsSection]]) -> [SettingsItem] {
        guard !model.query.trimmingCharacters(in: .whitespaces).isEmpty else { return [] }
        return SettingsPane.all.flatMap { pane in
            (sections[pane] ?? []).flatMap(\.items).filter { $0.matches(model.query) }
        }
    }
}

extension SettingsNav {
    fileprivate var isBar: Bool {
        if case .bar = self { true } else { false }
    }
}

private struct SettingsCloseButton: View {
    let model: SettingsModel

    var body: some View {
        IconButton(L10n.settingsClose, symbol: "xmark", tooltip: L10n.settingsCloseTooltip, action: model.close)
    }
}

private struct SettingsSearchField: View {
    @Bindable var model: SettingsModel
    let found: [SettingsItem]

    var body: some View {
        SearchField(
            L10n.settingsSearchPlaceholder,
            text: $model.query,
            clearLabel: L10n.windowSearchFieldClear,
            placeholder: L10n.settingsSearchPlaceholder,
            onSubmit: {
                if let first = found.first { model.open(first) }
            },
            onCommand: { selector in
                guard selector == #selector(NSResponder.cancelOperation(_:)), model.query.isEmpty else { return false }
                model.close()
                return true
            }
        )
        .onWindowGlass()
    }
}

/// The categories as a menu, with the search field below it.
private struct SettingsBar: View {
    @Bindable var model: SettingsModel
    let found: [SettingsItem]

    var body: some View {
        let pane = model.snapshot.pane
        VStack(spacing: Spacing.standard) {
            HStack(spacing: Spacing.standard) {
                // A menu, not a picker: choosing the shown category again ends a search.
                Menu {
                    ForEach(SettingsPane.all, id: \.self) { choice in
                        Toggle(isOn: Binding { choice == pane } set: { _ in model.select(choice) }) {
                            Label(choice.title, systemImage: choice.symbol)
                        }
                    }
                } label: {
                    Text(pane.title)
                }
                .fixedSize()
                .accessibilityLabel(L10n.settingsTitle)
                .accessibilityValue(pane.title)
                Spacer(minLength: 0)
                SettingsCloseButton(model: model)
            }
            .frame(height: Sizing.control)
            SettingsSearchField(model: model, found: found)
        }
        .padding(.horizontal, Spacing.standard)
        .padding(.top, Spacing.medium)
    }
}

private struct SettingsCategories: View {
    @Bindable var model: SettingsModel
    let found: [SettingsItem]

    var body: some View {
        let searching = !model.query.trimmingCharacters(in: .whitespaces).isEmpty
        VStack(alignment: .leading, spacing: Spacing.standard) {
            HStack {
                Text(L10n.settingsTitle)
                    .textRole(.heading, weight: .semibold)
                    .foregroundStyle(ColorRole.text)
                    .accessibilityAddTraits(.isHeader)
                Spacer()
                SettingsCloseButton(model: model)
            }
            .padding(.leading, Spacing.standard)
            .padding(.top, Spacing.medium)
            SettingsSearchField(model: model, found: found)
                .padding(.bottom, Spacing.small)
            VStack(spacing: 0) {
                ForEach(SettingsPane.all, id: \.self) { pane in
                    let shown = isShown(pane, searching: searching)
                    if pane == .sitePermissions, shown, SettingsPane.all.contains(where: { $0 != pane && isShown($0, searching: searching) }) {
                        Divider().padding(.vertical, Spacing.small)
                    }
                    if shown {
                        ListRow(pane.title, symbol: pane.symbol, isSelected: !searching && model.snapshot.pane == pane) {
                            model.select(pane)
                        }
                    }
                }
            }
            Spacer()
        }
        .padding(.horizontal, Spacing.standard)
        .padding(.bottom, Spacing.standard)
    }

    private func isShown(_ pane: SettingsPane, searching: Bool) -> Bool {
        !searching || found.contains(where: { $0.pane == pane })
    }
}

private struct SettingsPage: View {
    @Bindable var model: SettingsModel
    let sections: [SettingsPane: [SettingsSection]]
    let found: [SettingsItem]
    let narrow: Bool
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        let searching = !model.query.trimmingCharacters(in: .whitespaces).isEmpty
        ScrollViewReader { proxy in
            ScrollView {
                VStack(alignment: .leading, spacing: Spacing.section) {
                    if searching {
                        title(L10n.settingsSearchResults(query: model.query.trimmingCharacters(in: .whitespaces)))
                        results
                    } else {
                        title(model.snapshot.pane.title)
                        ForEach(sections[model.snapshot.pane] ?? []) { section in
                            Group {
                                if section.items.isEmpty {
                                    // A list with nothing in it: the heading and what fills it.
                                    SectionHeader(section.key.heading ?? "", description: section.description, icon: section.icon)
                                } else {
                                    FormSection(section.key.heading, description: section.description, icon: section.icon) {
                                        ForEach(section.items) { item in
                                            SettingsItemRow(item: item, highlighted: model.highlighted == item.id)
                                                .id(item.id)
                                        }
                                    }
                                }
                            }
                            .id(section.id)
                        }
                    }
                }
                // At least 0, so what does not fit is cut at the trailing edge instead of
                // widening the screen.
                .frame(minWidth: 0, maxWidth: Sizing.formWidth, alignment: .leading)
                .padding(.vertical, Spacing.section)
                .padding(.top, narrow ? 0 : Spacing.section)
                .padding(.horizontal, narrow ? Spacing.standard : Spacing.section)
                .frame(minWidth: 0, maxWidth: .infinity)
            }
            .safeAreaPadding(.top, model.snapshot.coveredTop)
            // A target set before this screen was first shown counts too.
            .onChange(of: model.scrollTarget, initial: true) { _, target in
                guard let target else { return }
                model.scrollTarget = nil
                // After the pane it is in has been laid out.
                DispatchQueue.main.async {
                    withMotion(.slide, reduceMotion: reduceMotion) {
                        proxy.scrollTo(target, anchor: target.hasPrefix("section/") ? .top : .center)
                    }
                }
            }
            .onChange(of: model.highlighted) { _, highlighted in
                guard let highlighted else { return }
                Task { @MainActor in
                    try? await Task.sleep(for: .seconds(Motion.highlightHold))
                    if model.highlighted == highlighted { model.highlighted = nil }
                }
            }
        }
    }

    private func title(_ text: String) -> some View {
        FormTitle(text)
    }

    @ViewBuilder private var results: some View {
        if found.isEmpty {
            EmptyState(L10n.settingsSearchNone, symbol: "magnifyingglass")
                .frame(maxWidth: .infinity)
        } else {
            ForEach(SettingsPane.all.filter { pane in found.contains { $0.pane == pane } }, id: \.self) { pane in
                FormSection(pane.title) {
                    ForEach(found.filter { $0.pane == pane }) { item in
                        FormLinkRow(item.title, detail: item.heading, label: L10n.windowRowLabel(title: item.title, detail: item.heading)) { model.open(item) }
                    }
                }
            }
        }
    }
}

private struct SettingsItemRow: View {
    let item: SettingsItem
    let highlighted: Bool
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        VStack(spacing: 0) {
            SettingsRow(item.title, description: item.description, help: item.helpButton, revealsControl: item.reveals) {
                item.control
            }
            if let detail = item.detail {
                detail
            }
        }
        .background {
            if highlighted {
                Rectangle().fill(Fill.selected)
            }
        }
        .animation(reduceMotion ? nil : Motion.fade.animation(reduceMotion: false), value: highlighted)
    }
}

/// Makes the settings screen for view `view` from a JSON `SettingsSnapshot`; returns a +1
/// retained NSView that fills what Rust gives it, or null if the snapshot cannot be read.
@_cdecl("noctis_ui_settings_view")
public func noctisUISettingsView(_ view: UInt64, _ json: UnsafePointer<UInt8>?, _ len: Int) -> UnsafeMutableRawPointer? {
    guard let snapshot = decode(SettingsSnapshot.self, json, len) else { return nil }
    let model = SettingsModel(snapshot: snapshot, rust: RustBridge(view: view))
    let host = SwiftScreenHost(viewID: view, model: model, rebuildsOnAppearance: false, measures: false, apply: { model, json, len in
        if let snapshot = decode(SettingsSnapshot.self, json, len) { model.apply(snapshot) }
    }, content: { SettingsScreen(model: $0).accessibilityPreview(debugAccessibility) })
    return Unmanaged.passRetained(host as NSView).toOpaque()
}

/// How the site permissions list is ordered: by origin (A to Z), or most recently used first.
enum SiteOrder: Hashable {
    case site
    case lastUsed
}
