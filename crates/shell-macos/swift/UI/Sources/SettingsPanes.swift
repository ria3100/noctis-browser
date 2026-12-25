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
        case .general, .appearance, .tabs: true
        default: false
        }
    }

    static func sections(model: SettingsModel) -> [SettingsPane: [SettingsSection]] {
        [
            .general: general(model),
            .appearance: appearance(model),
            .tabs: tabs(model),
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
                        .toggleStyle(.switch)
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
                    .toggleStyle(.switch)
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
                        .toggleStyle(.switch)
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
