// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import DesignSystem
import SwiftUI

/// The rows of the panes built in Swift. Controls show a change at once; Rust's next snapshot
/// confirms or corrects it.
@MainActor
enum SettingsPanes {
    /// Whether Swift draws `pane`; Rust's `Pane::in_swift` says the same.
    static func builtIn(_ pane: SettingsPane) -> Bool {
        switch pane {
        case .general, .appearance, .tabs, .browsing, .terminal, .privacy: true
        default: false
        }
    }

    static func sections(model: SettingsModel) -> [SettingsPane: [SettingsSection]] {
        [
            .general: general(model),
            .appearance: appearance(model),
            .tabs: tabs(model),
            .browsing: browsing(model),
            .terminal: terminal(model),
            .privacy: privacy(model),
        ]
    }

    // MARK: General

    private static func general(_ model: SettingsModel) -> [SettingsSection] {
        let snapshot = model.snapshot.general
        let system = SettingsSectionKey(pane: .general, id: "system", heading: L10n.settingsHeadingSystem)
        let shortcuts = SettingsSectionKey(pane: .general, id: "shortcuts", heading: L10n.settingsHeadingShortcutsHelp)
        var systemItems = [
            SettingsItem(
                "default-browser",
                in: system,
                title: L10n.settingsDefaultBrowser,
                description: snapshot.isDefaultBrowser ? L10n.settingsDefaultBrowserIsDefault : nil,
                help: L10n.settingsDefaultBrowserDescription
            ) {
                Button(L10n.settingsDefaultBrowserMake) { model.rust.send(.makeDefaultBrowser) }
                    .buttonStyle(.normal)
                    .disabled(snapshot.isDefaultBrowser)
            },
            SettingsItem(
                "language",
                in: system,
                title: L10n.settingsLanguage,
                description: L10n.settingsLanguageNote,
                help: L10n.settingsLanguageDescription,
                choices: [L10n.settingsLanguageSystem] + snapshot.languages.map(\.name)
            ) {
                Picker(L10n.settingsLanguage, selection: binding(model, \.general.chosenLanguage) { .setLanguage(code: $0) }) {
                    Text(L10n.settingsLanguageSystem).tag(String?.none)
                    ForEach(snapshot.languages, id: \.code) { language in
                        Text(language.name).tag(Optional(language.code))
                    }
                }
                .disabled(!snapshot.languageEditable)
            },
        ]
        if snapshot.restartNeeded {
            systemItems.append(SettingsItem("restart", in: system, title: L10n.settingsLanguageRestartTitle) {
                Button(L10n.settingsLanguageRestart) { model.rust.send(.restart) }
                    .buttonStyle(.normal)
            })
        }
        return [
            SettingsSection(key: system, items: systemItems),
            SettingsSection(key: shortcuts, items: [
                SettingsItem(
                    "close-window-shortcut",
                    in: shortcuts,
                    title: L10n.settingsCloseWindowShortcut,
                    help: L10n.settingsCloseWindowShortcutDescription
                ) {
                    Toggle(L10n.settingsCloseWindowShortcut, isOn: binding(model, \.general.closeWindowShortcut) { .setCloseWindowShortcut(on: $0) })
                        .formSwitch()
                },
                SettingsItem("tour", in: shortcuts, title: L10n.settingsTour) {
                    Button(L10n.settingsTourShow) { model.rust.send(.showTour) }
                        .buttonStyle(.normal)
                },
            ]),
        ]
    }

    // MARK: Appearance

    private static func appearance(_ model: SettingsModel) -> [SettingsSection] {
        let colors = SettingsSectionKey(pane: .appearance, id: "colors", heading: L10n.settingsHeadingColors)
        let themes: [(ThemeChoice, String)] = [
            (.system, L10n.windowThemeSystem), (.light, L10n.windowThemeLight), (.dark, L10n.windowThemeDark),
        ]
        return [
            SettingsSection(key: colors, items: [
                SettingsItem(
                    "theme",
                    in: colors,
                    title: L10n.settingsTheme,
                    description: L10n.settingsThemeDescription,
                    choices: themes.map(\.1)
                ) {
                    Picker(L10n.settingsTheme, selection: binding(model, \.appearance.theme) { .setTheme(theme: $0) }) {
                        ForEach(themes, id: \.0) { theme, title in
                            Text(title).tag(theme)
                        }
                    }
                },
            ]),
        ]
    }

    // MARK: Tabs

    private static func tabs(_ model: SettingsModel) -> [SettingsSection] {
        let snapshot = model.snapshot.tabs
        let behavior = SettingsSectionKey(pane: .tabs, id: "behavior", heading: L10n.settingsHeadingBehavior)
        let newTab = SettingsSectionKey(pane: .tabs, id: "new-tab", heading: L10n.settingsNewTab)
        let sleepTitle = { (minutes: UInt64) -> String in
            switch minutes {
            case 0: L10n.settingsTabSleepNever
            case ..<60: L10n.settingsTabSleepMinutes(minutes: Int(minutes))
            default: L10n.settingsTabSleepHours(hours: Int(minutes / 60))
            }
        }
        var behaviorItems = [
            SettingsItem(
                "sleep",
                in: behavior,
                title: L10n.settingsTabSleep,
                help: L10n.settingsTabSleepDescription,
                choices: snapshot.sleepChoices.map(sleepTitle)
            ) {
                Picker(L10n.settingsTabSleep, selection: binding(model, \.tabs.sleepMinutes) { .setTabSleep(minutes: $0) }) {
                    ForEach(snapshot.sleepChoices, id: \.self) { minutes in
                        Text(sleepTitle(minutes)).tag(minutes)
                    }
                }
            },
            SettingsItem(
                "site-stacks",
                in: behavior,
                title: L10n.sidebarSiteStacks,
                help: L10n.sidebarSiteStacksDescription
            ) {
                Toggle(L10n.sidebarSiteStacks, isOn: binding(model, \.tabs.siteStacks) { .setSiteStacks(on: $0) })
                    .formSwitch()
            },
        ]
        if !snapshot.neverStacked.isEmpty {
            behaviorItems.append(SettingsItem(
                "never-stacked",
                in: behavior,
                title: L10n.sidebarSiteStacksNever,
                description: snapshot.neverStacked.joined(separator: L10n.sidebarListSeparator)
            ) {
                Button(L10n.sidebarSiteStacksClearNever) { model.rust.send(.clearNeverStacked) }
                    .buttonStyle(.normal)
            })
        }
        return [
            SettingsSection(key: behavior, items: behaviorItems),
            SettingsSection(key: newTab, items: [
                SettingsItem(
                    "agent",
                    in: newTab,
                    title: L10n.settingsNewTabAgent,
                    help: L10n.settingsNewTabAgentDescription
                ) {
                    Toggle(L10n.settingsNewTabAgent, isOn: binding(model, \.tabs.newTabOpensAgent) { .setNewTabOpensAgent(on: $0) })
                        .formSwitch()
                },
            ]),
        ]
    }

    // MARK: Browsing

    private static func browsing(_ model: SettingsModel) -> [SettingsSection] {
        let snapshot = model.snapshot.browsing
        let search = SettingsSectionKey(pane: .browsing, id: "search", heading: L10n.settingsSearch)
        let downloads = SettingsSectionKey(pane: .browsing, id: "downloads", heading: L10n.settingsDownloads)
        let translation = SettingsSectionKey(pane: .browsing, id: "translation", heading: L10n.settingsTranslation)
        let zoom = SettingsSectionKey(pane: .browsing, id: "zoom", heading: L10n.settingsPageZoom)
        let video = SettingsSectionKey(pane: .browsing, id: "video", heading: L10n.settingsHeadingVideo)
        let engines: [(TranslationEngineChoice, String)] = [
            (.system, L10n.windowTranslationEngineSystem),
            (.claudeCode, L10n.windowTranslationEngineClaude),
            (.agy, L10n.windowTranslationEngineAgy),
        ]
        var translationItems = [
            SettingsItem(
                "engine",
                in: translation,
                title: L10n.settingsPageTranslation,
                description: L10n.settingsPageTranslationDescription,
                choices: engines.map(\.1)
            ) {
                Picker(L10n.settingsPageTranslation, selection: binding(model, \.browsing.translationEngine) { .setTranslationEngine(engine: $0) }) {
                    ForEach(engines, id: \.0) { engine, title in
                        Text(title).tag(engine)
                    }
                }
            },
        ]
        if !snapshot.translationModels.isEmpty {
            translationItems.append(SettingsItem(
                "model",
                in: translation,
                title: L10n.settingsTranslationModel,
                description: L10n.settingsTranslationModelDescription,
                choices: snapshot.translationModels.map(\.name)
            ) {
                Picker(L10n.settingsTranslationModel, selection: binding(model, \.browsing.translationModel) { .setTranslationModel(id: $0) }) {
                    ForEach(snapshot.translationModels, id: \.id) { choice in
                        Text(choice.name).tag(choice.id)
                    }
                }
            })
        }
        let percent = { (zoom: Double) in "\(Int((zoom * 100).rounded()))%" }
        // The level the default is closest to, so a stored value between levels still shows one.
        let defaultLevel = snapshot.zoomLevels.min { abs($0 - snapshot.defaultZoom) < abs($1 - snapshot.defaultZoom) } ?? snapshot.defaultZoom
        var zoomItems = [
            SettingsItem(
                "default",
                in: zoom,
                title: L10n.settingsDefaultZoom,
                help: L10n.settingsDefaultZoomDescription,
                choices: snapshot.zoomLevels.map(percent)
            ) {
                Picker(L10n.settingsDefaultZoom, selection: Binding {
                    defaultLevel
                } set: { level in
                    model.snapshot.browsing.defaultZoom = level
                    model.rust.send(.setDefaultZoom(zoom: level))
                }) {
                    ForEach(snapshot.zoomLevels, id: \.self) { level in
                        Text(percent(level)).tag(level)
                    }
                }
            },
        ]
        zoomItems += snapshot.siteZooms.map { site in
            SettingsItem("site-\(site.host)", in: zoom, title: site.host, description: percent(site.zoom), reveals: true) {
                Button(L10n.settingsSiteZoomReset) { model.rust.send(.run(command: .resetSiteZoom(host: site.host))) }
                    .buttonStyle(.normal)
            }
        }
        return [
            SettingsSection(key: search, items: [
                SettingsItem(
                    "engine",
                    in: search,
                    title: L10n.settingsSearchEngine,
                    choices: snapshot.searchEngines.map(\.name)
                ) {
                    Picker(L10n.settingsSearchEngine, selection: binding(model, \.browsing.searchEngine) { .setSearchEngine(key: $0) }) {
                        ForEach(snapshot.searchEngines, id: \.key) { engine in
                            Text(engine.name).tag(engine.key)
                        }
                    }
                },
                SettingsItem(
                    "suggestions",
                    in: search,
                    title: L10n.settingsSearchSuggestions,
                    description: L10n.settingsSearchSuggestionsNote,
                    help: L10n.settingsSearchSuggestionsDescription
                ) {
                    Toggle(L10n.settingsSearchSuggestions, isOn: binding(model, \.browsing.searchSuggestions) { .setSearchSuggestions(on: $0) })
                        .formSwitch()
                },
            ]),
            SettingsSection(key: downloads, items: [
                SettingsItem("folder", in: downloads, title: L10n.settingsDownloadFolder, description: snapshot.downloadFolder) {
                    Button(L10n.settingsDownloadFolderChoose) { model.rust.send(.chooseDownloadFolder) }
                        .buttonStyle(.normal)
                },
                SettingsItem(
                    "ask",
                    in: downloads,
                    title: L10n.settingsDownloadAsk,
                    help: L10n.settingsDownloadAskDescription
                ) {
                    Toggle(L10n.settingsDownloadAsk, isOn: binding(model, \.browsing.askWhereToSave) { .setAskWhereToSave(on: $0) })
                        .formSwitch()
                },
            ]),
            SettingsSection(key: translation, items: translationItems),
            SettingsSection(key: zoom, items: zoomItems),
            SettingsSection(key: video, items: [
                SettingsItem(
                    "auto-pip",
                    in: video,
                    title: L10n.settingsAutoPictureInPicture,
                    help: L10n.settingsAutoPictureInPictureDescription
                ) {
                    Toggle(L10n.settingsAutoPictureInPicture, isOn: binding(model, \.browsing.autoPictureInPicture) { .setAutoPictureInPicture(on: $0) })
                        .formSwitch()
                },
            ]),
        ]
    }

    // MARK: Terminal

    private static func terminal(_ model: SettingsModel) -> [SettingsSection] {
        let snapshot = model.snapshot.terminal
        let main = SettingsSectionKey(pane: .terminal, id: "terminal", heading: nil)
        let appearance = SettingsSectionKey(pane: .terminal, id: "appearance", heading: L10n.settingsHeadingTerminalAppearance)
        let behavior = SettingsSectionKey(pane: .terminal, id: "behavior", heading: L10n.settingsHeadingBehavior)
        let themes: [(TerminalThemeChoice, String)] = [
            (.system, L10n.settingsTerminalThemeSystem),
            (.light, L10n.settingsTerminalThemeLight),
            (.dark, L10n.settingsTerminalThemeDark),
        ]
        let points = { (size: UInt32) in size == 0 ? L10n.settingsTerminalFromGhostty : L10n.settingsTerminalPoints(size: Int(size)) }
        let megabytes = { (size: UInt32) in size == 0 ? L10n.settingsTerminalFromGhostty : L10n.settingsTerminalMegabytes(size: Int(size)) }
        let toggle = { (title: String, path: WritableKeyPath<SettingsSnapshot, Bool>, action: @escaping (Bool) -> Action) in
            Toggle(title, isOn: binding(model, path, action: action)).formSwitch()
        }
        return [
            SettingsSection(key: main, items: [
                SettingsItem(
                    "use",
                    in: main,
                    title: L10n.settingsUseTerminal,
                    description: L10n.settingsUseTerminalNote,
                    help: L10n.settingsUseTerminalDescription
                ) {
                    toggle(L10n.settingsUseTerminal, \.terminal.enabled) { .setTerminalEnabled(on: $0) }
                },
            ]),
            SettingsSection(key: appearance, items: [
                SettingsItem(
                    "theme",
                    in: appearance,
                    title: L10n.settingsTerminalTheme,
                    help: L10n.settingsTerminalThemeDescription,
                    choices: themes.map(\.1)
                ) {
                    Picker(L10n.settingsTerminalTheme, selection: binding(model, \.terminal.theme) { .setTerminalTheme(theme: $0) }) {
                        ForEach(themes, id: \.0) { theme, title in
                            Text(title).tag(theme)
                        }
                    }
                },
                SettingsItem(
                    "theme-name",
                    in: appearance,
                    title: L10n.settingsTerminalThemeName,
                    help: L10n.settingsTerminalThemeNameDescription
                ) {
                    SavingField(L10n.settingsTerminalThemeName, value: snapshot.themeName) { model.rust.send(.setTerminalThemeName(name: $0)) }
                },
                SettingsItem("font", in: appearance, title: L10n.settingsTerminalFont) {
                    SavingField(L10n.settingsTerminalFont, value: snapshot.fontFamily) { model.rust.send(.setTerminalFont(family: $0)) }
                },
                SettingsItem(
                    "font-size",
                    in: appearance,
                    title: L10n.settingsTerminalFontSize,
                    choices: snapshot.fontSizes.map(points)
                ) {
                    Picker(L10n.settingsTerminalFontSize, selection: binding(model, \.terminal.fontSize) { .setTerminalFontSize(points: $0) }) {
                        ForEach(snapshot.fontSizes, id: \.self) { size in
                            Text(points(size)).tag(size)
                        }
                    }
                },
            ]),
            SettingsSection(key: behavior, items: [
                SettingsItem(
                    "scrollback",
                    in: behavior,
                    title: L10n.settingsTerminalScrollback,
                    description: L10n.settingsTerminalScrollbackDescription,
                    choices: snapshot.scrollbackSizes.map(megabytes)
                ) {
                    Picker(L10n.settingsTerminalScrollback, selection: binding(model, \.terminal.scrollbackMegabytes) { .setTerminalScrollback(megabytes: $0) }) {
                        ForEach(snapshot.scrollbackSizes, id: \.self) { size in
                            Text(megabytes(size)).tag(size)
                        }
                    }
                },
                SettingsItem("option-as-meta", in: behavior, title: L10n.settingsTerminalOptionAsMeta, help: L10n.settingsTerminalOptionAsMetaDescription) {
                    toggle(L10n.settingsTerminalOptionAsMeta, \.terminal.optionAsMeta) { .setTerminalOptionAsMeta(on: $0) }
                },
                SettingsItem("notify", in: behavior, title: L10n.settingsTerminalNotify, help: L10n.settingsTerminalNotifyDescription) {
                    toggle(L10n.settingsTerminalNotify, \.terminal.notifyFinished) { .setTerminalNotify(on: $0) }
                },
                SettingsItem(
                    "restore-content",
                    in: behavior,
                    title: L10n.settingsTerminalRestoreContent,
                    description: L10n.settingsTerminalRestoreContentNote,
                    help: L10n.settingsTerminalRestoreContentDescription
                ) {
                    toggle(L10n.settingsTerminalRestoreContent, \.terminal.restoreContent) { .setTerminalRestoreContent(on: $0) }
                },
                SettingsItem("prevent-sleep", in: behavior, title: L10n.settingsTerminalPreventSleep, help: L10n.settingsTerminalPreventSleepDescription) {
                    toggle(L10n.settingsTerminalPreventSleep, \.terminal.preventSleep) { .setTerminalPreventSleep(on: $0) }
                },
            ]),
        ]
    }

    // MARK: Privacy

    private static func privacy(_ model: SettingsModel) -> [SettingsSection] {
        let snapshot = model.snapshot.privacy
        let protection = SettingsSectionKey(pane: .privacy, id: "protection", heading: L10n.settingsHeadingProtection)
        let unblocked = SettingsSectionKey(pane: .privacy, id: "unblocked", heading: L10n.settingsUnblockedSites)
        let filters = SettingsSectionKey(pane: .privacy, id: "filter-lists", heading: L10n.settingsFilterLists)
        let data = SettingsSectionKey(pane: .privacy, id: "browsing-data", heading: L10n.settingsBrowsingData)
        let status = { (updated: String?, failed: Bool, downloading: Bool) -> String in
            if downloading { return L10n.settingsFilterListUpdating }
            guard let updated else { return L10n.settingsFilterListNever }
            return failed ? L10n.settingsFilterListFailed(date: updated) : L10n.settingsFilterListUpdated(date: updated)
        }
        var filterItems = [
            SettingsItem(
                "last-update",
                in: filters,
                title: L10n.settingsFilterListsLastUpdate,
                description: status(snapshot.filterListsUpdated, snapshot.filterLists.contains(where: \.failed), snapshot.filterListsDownloading),
                help: L10n.settingsFilterListsDescription
            ) {
                Button(L10n.settingsFilterListsUpdate) { model.rust.send(.updateFilterLists) }
                    .buttonStyle(.normal)
                    .disabled(!snapshot.contentBlocking || snapshot.filterListsDownloading)
            },
            SettingsItem("details", in: filters, title: L10n.settingsFilterListsDetails) {
                IconButton(
                    L10n.settingsFilterListsDetails,
                    symbol: model.filterListDetailsShown ? "chevron.down" : "chevron.right",
                    isOn: model.filterListDetailsShown
                ) {
                    model.filterListDetailsShown.toggle()
                }
            },
        ]
        if model.filterListDetailsShown {
            filterItems += snapshot.filterLists.map { list in
                SettingsItem("list-\(list.name)", in: filters, title: list.name) {
                    Text(status(list.updated, list.failed, list.downloading))
                        .textRole(.caption)
                        .foregroundStyle(ColorRole.secondaryText)
                }
            }
        }
        let toggle = { (title: String, path: WritableKeyPath<SettingsSnapshot, Bool>, action: @escaping (Bool) -> Action) in
            Toggle(title, isOn: binding(model, path, action: action)).formSwitch()
        }
        return [
            SettingsSection(key: protection, items: [
                SettingsItem("content-blocking", in: protection, title: L10n.settingsContentBlocking, help: L10n.settingsContentBlockingDescription) {
                    toggle(L10n.settingsContentBlocking, \.privacy.contentBlocking) { .setContentBlocking(on: $0) }
                },
                SettingsItem("cookie-consent", in: protection, title: L10n.privacyCookieConsent, help: L10n.privacyCookieConsentDescription) {
                    toggle(L10n.privacyCookieConsent, \.privacy.cookieConsent) { .setCookieConsent(on: $0) }
                },
                SettingsItem("https-only", in: protection, title: L10n.settingsHttpsOnly, help: L10n.settingsHttpsOnlyDescription) {
                    toggle(L10n.settingsHttpsOnly, \.privacy.httpsOnly) { .setHttpsOnly(on: $0) }
                },
            ]),
            SettingsSection(
                key: unblocked,
                description: snapshot.unblocked.isEmpty ? L10n.settingsUnblockedNone : nil,
                items: snapshot.unblocked.map { site in
                    SettingsItem("\(site.profile)/\(site.domain)", in: unblocked, title: site.domain, description: site.profileName, reveals: true) {
                        Button(L10n.settingsBlockAgain) { model.rust.send(.blockSiteAgain(profile: site.profile, domain: site.domain)) }
                            .buttonStyle(.normal)
                    }
                }
            ),
            SettingsSection(key: filters, items: filterItems),
            SettingsSection(key: data, items: [
                SettingsItem(
                    "clear",
                    in: data,
                    title: L10n.settingsClearBrowsingData,
                    description: L10n.settingsClearBrowsingDataDescription
                ) {
                    Button(L10n.settingsClear) { model.rust.send(.clearBrowsingData) }
                        .buttonStyle(.destructive)
                }
            ]),
        ]
    }

    /// A control's value in the snapshot: set at once there, and sent to Rust as `action`.
    private static func binding<Value>(
        _ model: SettingsModel,
        _ path: WritableKeyPath<SettingsSnapshot, Value>,
        action: @escaping (Value) -> Action
    ) -> Binding<Value> {
        Binding {
            model.snapshot[keyPath: path]
        } set: { value in
            model.snapshot[keyPath: path] = value
            model.rust.send(action(value))
        }
    }
}

/// A form field that saves on Return or when it loses focus; empty shows that the Ghostty config's
/// value is kept. It takes Rust's value again whenever that changes.
private struct SavingField: View {
    let label: String
    let value: String
    let save: (String) -> Void
    @State private var text: String

    init(_ label: String, value: String, save: @escaping (String) -> Void) {
        self.label = label
        self.value = value
        self.save = save
        _text = State(initialValue: value)
    }

    var body: some View {
        InputField(label, text: $text, placeholder: L10n.settingsTerminalFromGhostty, onSubmit: commit, onEndEditing: commit)
            .frame(width: Sizing.formField)
            .onChange(of: value) { _, newValue in text = newValue }
    }

    private func commit() {
        if text != value { save(text) }
    }
}
