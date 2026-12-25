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
        case .general, .appearance, .tabs, .browsing: true
        default: false
        }
    }

    static func sections(model: SettingsModel) -> [SettingsPane: [SettingsSection]] {
        [
            .general: general(model),
            .appearance: appearance(model),
            .tabs: tabs(model),
            .browsing: browsing(model),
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
