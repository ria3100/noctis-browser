// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import DesignSystem
import SwiftUI

/// The rows of the panes. Controls show a change at once; Rust's next snapshot
/// confirms or corrects it.
@MainActor
enum SettingsPanes {
    static func sections(model: SettingsModel) -> [SettingsPane: [SettingsSection]] {
        [
            .general: general(model),
            .appearance: appearance(model),
            .tabs: tabs(model),
            .browsing: browsing(model),
            .terminal: terminal(model),
            .privacy: privacy(model),
            .agent: agent(model),
            .extensions: extensions(model),
            .sitePermissions: sitePermissions(model),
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

    // MARK: Site permissions

    private static func sitePermissions(_ model: SettingsModel) -> [SettingsSection] {
        let snapshot = model.snapshot.sitePermissions
        let defaults = SettingsSectionKey(pane: .sitePermissions, id: "defaults", heading: L10n.settingsPermissionDefaults)
        let sites = SettingsSectionKey(pane: .sitePermissions, id: "sites", heading: L10n.privacyColumnSite)
        let space = snapshot.space
        var siteItems = [
            SettingsItem(
                "space",
                in: sites,
                title: L10n.privacySpace,
                description: L10n.privacySitePermissionsNote,
                choices: snapshot.spaces.map(\.label)
            ) {
                Picker(L10n.privacySpace, selection: Binding { space } set: { model.rust.send(.showPermissionsOfSpace(space: $0)) }) {
                    ForEach(snapshot.spaces, id: \.id) { choice in
                        Text(menuTitle(choice.label)).tag(choice.id)
                    }
                }
            },
        ]
        if snapshot.sites.isEmpty {
            siteItems.append(SettingsItem("empty", in: sites, title: L10n.privacySitePermissionsEmpty) { EmptyView() })
        } else {
            siteItems.append(SettingsItem(
                "order",
                in: sites,
                title: L10n.privacySortBy,
                choices: [L10n.privacyColumnSite, L10n.privacyColumnLastUsed]
            ) {
                SiteOrderControl(model: model)
            })
            let kinds = snapshot.kinds.enumerated().map { KindCell(id: $0.offset, kind: $0.element) }
            let caption = { (cell: KindCell) in cell.kind.title(space: snapshot.spaceName) }
            siteItems += orderedSites(model).map { site in
                let origin = site.origin
                return SettingsItem(
                    "site/\(origin)",
                    in: sites,
                    title: origin,
                    description: site.lastUsedText.map { L10n.privacyLastUsedOn(date: $0) }
                ) {
                    Button(L10n.privacyForget) { model.rust.send(.forgetSitePermissions(space: space, origin: origin)) }
                        .buttonStyle(.normal)
                        .help(L10n.privacyForgetRecord)
                }
                .with(detail: ChoiceGrid(kinds, caption: caption) { cell in
                    let current = site.choices.indices.contains(cell.id) ? site.choices[cell.id] : .ask
                    Picker(caption(cell), selection: Binding { current } set: {
                        model.rust.send(.setSitePermission(space: space, origin: origin, permission: cell.kind, choice: $0))
                    }) {
                        Text(L10n.privacyChoiceAsk).tag(PermissionChoice.ask)
                        Text(L10n.privacyAllow).tag(PermissionChoice.allow)
                        Text(L10n.privacyDeny).tag(PermissionChoice.deny)
                    }
                    .accessibilityLabel(L10n.privacyPermissionForSite(permission: caption(cell), site: origin))
                })
            }
        }
        return [
            SettingsSection(key: defaults, items: snapshot.defaults.map { row in
                let title = row.permission.title(space: snapshot.spaceName)
                return SettingsItem(
                    "default/\(title)",
                    in: defaults,
                    title: title,
                    choices: [L10n.privacyChoiceAsk, L10n.privacyDeny]
                ) {
                    Picker(title, selection: Binding { row.deny } set: { model.rust.send(.setPermissionDefault(permission: row.permission, deny: $0)) }) {
                        Text(L10n.privacyChoiceAsk).tag(false)
                        Text(L10n.privacyDeny).tag(true)
                    }
                }
            }),
            SettingsSection(key: sites, items: siteItems),
        ]
    }

    private static func orderedSites(_ model: SettingsModel) -> [SitePermissionRow] {
        let sites = model.snapshot.sitePermissions.sites
        let ordered = switch model.siteOrder {
        case .site: sites
        case .lastUsed: sites.sorted { ($0.lastUsed ?? 0) > ($1.lastUsed ?? 0) }
        }
        return model.siteOrderReversed ? ordered.reversed() : ordered
    }

    // MARK: Extensions

    private static func extensions(_ model: SettingsModel) -> [SettingsSection] {
        let snapshot = model.snapshot.extensions
        let add = SettingsSectionKey(pane: .extensions, id: "add", heading: nil)
        var sections = [
            SettingsSection(key: add, items: [
                SettingsItem("add", in: add, title: L10n.extensionsAddTitleRow, help: L10n.extensionsAddDescription) {
                    Menu(L10n.extensionsAddMenu) {
                        Button(L10n.extensionsAddFromStore) { model.rust.send(.addExtensionFromStore) }
                        Button(L10n.extensionsAddFromFile) { model.rust.send(.addExtensionFromFile) }
                        Menu(L10n.extensionsAddSafari) {
                            if snapshot.safari.isEmpty {
                                Button(L10n.extensionsSafariNone) {}.disabled(true)
                            }
                            ForEach(snapshot.safari, id: \.path) { found in
                                Button(found.name) { model.rust.send(.addSafariExtension(path: found.path)) }
                            }
                        }
                    }
                    .fixedSize()
                },
            ]),
        ]
        sections += snapshot.extensions.map { extensionSection(model, $0) }
        return sections
    }

    private static func extensionSection(_ model: SettingsModel, _ row: ExtensionRow) -> SettingsSection {
        let name = row.name ?? L10n.extensionsUnreadable
        let key = SettingsSectionKey(pane: .extensions, id: row.id, heading: row.version.isEmpty ? name : "\(name)  \(row.version)")
        let id = row.id
        var info = [row.source.title]
        if let error = row.loadError { info.append(L10n.extensionsLoadFailed(error: error)) }
        if !row.unsupported.isEmpty {
            info.append(L10n.extensionsUnsupportedPermissions(permissions: row.unsupported.joined(separator: L10n.extensionsListSeparator)))
        }
        var items = [
            SettingsItem("source", in: key, title: L10n.extensionsSource, description: info.joined(separator: "\n")) {
                Button(L10n.extensionsRemove) { model.rust.send(.removeExtension(id: id)) }
                    .buttonStyle(.destructive)
            },
        ]
        if let update = row.heldUpdate {
            var lines: [String] = []
            if !update.sites.isEmpty { lines.append(L10n.extensionsInstallSites(sites: update.sites.joined(separator: L10n.extensionsListSeparator))) }
            if !update.permissions.isEmpty {
                lines.append(L10n.extensionsInstallPermissions(permissions: update.permissions.joined(separator: L10n.extensionsListSeparator)))
            }
            items.append(SettingsItem(
                "update",
                in: key,
                title: L10n.extensionsUpdateAvailable(version: update.version),
                description: lines.isEmpty ? nil : lines.joined(separator: "\n")
            ) {
                Button(L10n.extensionsUpdateReview) { model.rust.send(.reviewExtensionUpdate(id: id)) }
                    .buttonStyle(.normal)
            })
        }
        switch row.profiles {
        case let .single(enabled):
            items.append(SettingsItem("enabled", in: key, title: L10n.extensionsEnabled) {
                Toggle(L10n.extensionsEnabled, isOn: Binding { enabled } set: { model.rust.send(.setExtensionEnabled(id: id, on: $0)) })
                    .formSwitch()
            })
        case let .several(all, enabled):
            let description: String? = all ? nil : (enabled.isEmpty ? L10n.extensionsProfilesNone : enabled.joined(separator: L10n.extensionsListSeparator))
            items.append(SettingsItem(
                "profiles",
                in: key,
                title: L10n.extensionsProfiles,
                description: description,
                choices: [L10n.extensionsProfilesAll, L10n.extensionsProfilesChosen]
            ) {
                // A menu, not a picker: choosing Chosen Profiles… again asks again.
                Menu(all ? L10n.extensionsProfilesAll : L10n.extensionsProfilesChosen) {
                    Button(L10n.extensionsProfilesAll) { model.rust.send(.setExtensionEnabled(id: id, on: true)) }
                    Button(L10n.extensionsProfilesChosen) { model.rust.send(.chooseExtensionProfiles(id: id)) }
                }
                .fixedSize()
            })
        }
        items.append(SettingsItem("private", in: key, title: L10n.extensionsPrivate, description: L10n.extensionsPrivateDescription) {
            Toggle(L10n.extensionsPrivate, isOn: Binding { row.inPrivate } set: { model.rust.send(.setExtensionPrivate(id: id, on: $0)) })
                .formSwitch()
        })
        let limited = row.allowedSites != nil
        items.append(SettingsItem(
            "site-access",
            in: key,
            title: L10n.extensionsSiteAccess,
            description: limited ? L10n.extensionsSiteAccessAllowedNote : L10n.extensionsSiteAccessAllDescription,
            help: limited ? L10n.extensionsSiteAccessAllowedDescription : nil,
            choices: [L10n.extensionsSiteAccessAll, L10n.extensionsSiteAccessAllowed]
        ) {
            Picker(L10n.extensionsSiteAccess, selection: Binding { limited } set: { model.rust.send(.setExtensionSiteAccess(id: id, limited: $0)) }) {
                Text(L10n.extensionsSiteAccessAll).tag(false)
                Text(L10n.extensionsSiteAccessAllowed).tag(true)
            }
        })
        items += (row.allowedSites ?? []).map { host in
            SettingsItem("site/\(host)", in: key, title: host, reveals: true) {
                Button(L10n.extensionsSiteRemove) { model.rust.send(.removeExtensionSite(id: id, host: host)) }
                    .buttonStyle(.normal)
            }
        }
        items.append(SettingsItem("pin", in: key, title: L10n.extensionsPin, help: L10n.extensionsPinDescription) {
            Toggle(L10n.extensionsPin, isOn: Binding { row.pinned } set: { model.rust.send(.setExtensionPinned(id: id, on: $0)) })
                .formSwitch()
        })
        if row.hasOptions {
            items.append(SettingsItem("options", in: key, title: L10n.extensionsOptions, help: L10n.extensionsOptionsDescription) {
                Button(L10n.extensionsOptionsOpen) { model.rust.send(.openExtensionOptions(id: id)) }
                    .buttonStyle(.normal)
            })
        }
        return SettingsSection(key: key, description: row.description, icon: row.icon, items: items)
    }

    // MARK: Agent

    private static func agent(_ model: SettingsModel) -> [SettingsSection] {
        let snapshot = model.snapshot.agent
        let safety = SettingsSectionKey(pane: .agent, id: "safety", heading: L10n.settingsHeadingSafety)
        let clients = SettingsSectionKey(pane: .agent, id: "clients", heading: L10n.agentClients)
        let prompts = SettingsSectionKey(pane: .agent, id: "prompts", heading: L10n.agentPrompts)
        let recipes = SettingsSectionKey(pane: .agent, id: "recipes", heading: L10n.recipesHeading)
        let confirmChoices: [(Bool, String)] = [(false, L10n.settingsAgentConfirmSite), (true, L10n.settingsAgentConfirmRisky)]
        let run = { (command: Command) in model.rust.send(.run(command: command)) }
        return [
            SettingsSection(key: safety, items: [
                SettingsItem(
                    "confirm",
                    in: safety,
                    title: L10n.settingsAgentConfirm,
                    description: L10n.settingsAgentConfirmNote,
                    help: L10n.settingsAgentConfirmDescription,
                    choices: confirmChoices.map(\.1)
                ) {
                    Picker(L10n.settingsAgentConfirm, selection: binding(model, \.agent.confirmsRiskyOnly) { .setAgentConfirmsRiskyOnly(on: $0) }) {
                        ForEach(confirmChoices, id: \.0) { value, title in
                            Text(title).tag(value)
                        }
                    }
                },
            ]),
            SettingsSection(key: clients, items: clientItems(model, in: clients, run: run)),
            SettingsSection(key: prompts, items: promptItems(model, in: prompts, run: run)),
            SettingsSection(key: recipes, items: recipeItems(model, in: recipes, run: run)),
        ]
    }

    private static func clientItems(_ model: SettingsModel, in section: SettingsSectionKey, run: @escaping (Command) -> Void) -> [SettingsItem] {
        let snapshot = model.snapshot.agent
        let targetTitle = { (row: ConnectTargetRow) -> String in
            switch row.target {
            case let .space(label): label
            case let .createAgents(space, profileName):
                L10n.agentClientsCreateOnConnect(space: profileName.map { L10n.spacesSpaceInProfile(space: space, profile: $0) } ?? space)
            }
        }
        var items = [
            SettingsItem(
                "allow-connections",
                in: section,
                title: L10n.agentClientsAllowConnections,
                description: L10n.agentClientsAllowConnectionsNote,
                help: L10n.agentClientsAllowConnectionsDescription
            ) {
                Toggle(L10n.agentClientsAllowConnections, isOn: binding(model, \.agent.connectionsAllowed) { .setAgentConnections(on: $0) })
                    .formSwitch()
            },
            SettingsItem(
                "default-space",
                in: section,
                title: L10n.agentClientsDefaultSpace,
                help: L10n.agentClientsDefaultSpaceDescription,
                choices: snapshot.spaces.map(\.label)
            ) {
                Picker(L10n.agentClientsDefaultSpace, selection: binding(model, \.agent.defaultSpace) { .setAgentDefaultSpace(space: $0) }) {
                    ForEach(snapshot.spaces, id: \.id) { space in
                        Text(menuTitle(space.label)).tag(space.id)
                    }
                }
            },
            SettingsItem(
                "connect-space",
                in: section,
                title: L10n.agentClientsConnectSpace,
                help: L10n.agentClientsConnectSpaceDescription,
                choices: snapshot.connectTargets.map(targetTitle)
            ) {
                ConnectSpaceControl(model: model, title: targetTitle)
            },
        ]
        items += snapshot.clients.map { client in
            switch client.state {
            case .registered:
                return SettingsItem("client-\(client.key)", in: section, title: client.title, help: L10n.agentClientsRegistered(file: client.location)) {
                    HStack(spacing: Spacing.standard) {
                        Label(L10n.agentClientsRegisteredStatus, systemImage: "checkmark.circle")
                            .textRole(.body)
                            .foregroundStyle(ColorRole.secondaryText)
                        Menu("…") {
                            Button(L10n.agentClientsShowContent) { run(.showAgentClientContent(client: client.key)) }
                            Button(L10n.agentClientsShowInFinder) { run(.revealAgentClientConfig(client: client.key)) }
                            Button(L10n.agentClientsUnregister) { run(.unregisterAgentClient(client: client.key)) }
                        }
                        .menuStyle(.button)
                        .fixedSize()
                        .help(L10n.agentClientsMore)
                        .accessibilityLabel(L10n.agentClientsMore)
                    }
                }
            case .registeredElsewhere, .notRegistered:
                let elsewhere = client.state == .registeredElsewhere
                return SettingsItem(
                    "client-\(client.key)",
                    in: section,
                    title: client.title,
                    description: snapshot.testBuild ? L10n.agentClientsTestBuild : (elsewhere ? L10n.agentClientsRegisteredElsewhere(file: client.location) : nil),
                    help: elsewhere ? nil : L10n.agentClientsNotRegistered(file: client.location)
                ) {
                    Button(elsewhere ? L10n.agentClientsReregister : L10n.agentClientsRegister) { run(.registerAgentClient(client: client.key)) }
                        .buttonStyle(.normal)
                        .disabled(snapshot.testBuild)
                }
            }
        }
        items += snapshot.approved.map { approved in
            SettingsItem(
                "approved-\(approved.key)-\(approved.space)",
                in: section,
                title: L10n.agentClientsApproved(name: approved.name, space: approved.spaceLabel ?? L10n.agentClientsUnknownSpace),
                description: approved.path,
                reveals: true
            ) {
                Button(L10n.agentClientsRevoke) { run(.revokeAgentClient(client: approved.key, space: approved.space)) }
                    .buttonStyle(.destructive)
            }
        }
        return items
    }

    private static func promptItems(_ model: SettingsModel, in section: SettingsSectionKey, run: @escaping (Command) -> Void) -> [SettingsItem] {
        let rows = model.snapshot.agent.prompts
        var items = rows.enumerated().map { index, prompt in
            SettingsItem(
                "prompt-\(prompt.id)",
                in: section,
                title: prompt.name,
                description: L10n.agentPromptsRowDescription(text: shortened(prompt.text), target: prompt.target.title, delivery: prompt.delivery.title),
                reveals: true
            ) {
                WrappingControls {
                    IconButton(L10n.agentPromptsMoveUp, symbol: "chevron.up") { run(.moveQuickPrompt(prompt: prompt.id, up: true)) }
                        .disabled(index == 0)
                    IconButton(L10n.agentPromptsMoveDown, symbol: "chevron.down") { run(.moveQuickPrompt(prompt: prompt.id, up: false)) }
                        .disabled(index == rows.count - 1)
                } second: {
                    Button(L10n.agentPromptsEditButton) { run(.editQuickPrompt(prompt: prompt.id)) }
                        .buttonStyle(.normal)
                    Button(L10n.agentPromptsDeleteAsk) { run(.deleteQuickPrompt(prompt: prompt.id)) }
                        .buttonStyle(.destructive)
                }
            }
        }
        items.append(SettingsItem("add-prompt", in: section, title: L10n.agentPromptsAdd, help: L10n.agentPromptsAddDescription) {
            Button(L10n.agentPromptsAddButton) { model.rust.send(.addQuickPrompt) }
                .buttonStyle(.normal)
        })
        return items
    }

    private static func recipeItems(_ model: SettingsModel, in section: SettingsSectionKey, run: @escaping (Command) -> Void) -> [SettingsItem] {
        let time = { (minute: UInt32) in "\(minute / 60):" + String(format: "%02d", minute % 60) }
        var items = model.snapshot.agent.recipes.map { recipe in
            let space = recipe.spaceLabel ?? L10n.recipesSpaceRemoved
            let schedule: String? = switch recipe.schedule {
            case .none: nil
            case let .daily(minute): L10n.recipesScheduleDailyAt(time: time(minute))
            case let .weekly(weekdayName, minute): L10n.recipesScheduleWeeklyAt(weekday: weekdayName, time: time(minute))
            case let .every(hours): L10n.recipesScheduleEvery(hours: Int(hours))
            }
            let summary = schedule.map { L10n.recipesSummaryScheduled(space: space, agent: recipe.agent, schedule: $0) }
                ?? L10n.recipesSummary(space: space, agent: recipe.agent)
            return SettingsItem(
                "recipe-\(recipe.id)",
                in: section,
                title: recipe.name,
                description: "\(summary)\n\(shortened(recipe.prompt))",
                reveals: true
            ) {
                WrappingControls {
                    Button(recipe.asksVariables ? L10n.recipesRunAsk : L10n.recipesRun) { run(.runRecipe(recipe: recipe.id)) }
                        .buttonStyle(.normal)
                } second: {
                    Button(L10n.recipesEdit) { run(.editRecipe(recipe: recipe.id)) }
                        .buttonStyle(.normal)
                    Button(L10n.recipesDeleteAsk) { run(.deleteRecipe(recipe: recipe.id)) }
                        .buttonStyle(.destructive)
                }
            }
        }
        items.append(SettingsItem("add-recipe", in: section, title: L10n.recipesAdd, help: L10n.recipesAddDescription) {
            Button(L10n.recipesAddButton) { model.rust.send(.addRecipe) }
                .buttonStyle(.normal)
        })
        return items
    }

    /// The start of a prompt on one line, as the rows show it.
    private static func shortened(_ text: String) -> String {
        let flat = text.replacingOccurrences(of: "\n", with: " ")
        return flat.count <= promptPreviewLength ? flat : String(flat.prefix(promptPreviewLength)) + "…"
    }

    private static let promptPreviewLength = 60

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

/// Two groups of controls in a row, or the second below the first where the row is too narrow.
private struct WrappingControls<First: View, Second: View>: View {
    @ViewBuilder let first: First
    @ViewBuilder let second: Second

    var body: some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: Spacing.standard) {
                first
                second
            }
            VStack(alignment: .leading, spacing: Spacing.standard) {
                HStack(spacing: Spacing.standard) { first }
                HStack(spacing: Spacing.standard) { second }
            }
        }
    }
}

extension QuickPromptTarget {
    var title: String {
        switch self {
        case .page: L10n.agentPromptTargetPage
        case .pageAndOther: L10n.agentPromptTargetPageAndOther
        case .spaceTabs: L10n.agentPromptTargetSpaceTabs
        case .none: L10n.agentPromptTargetNone
        }
    }
}

extension QuickPromptDelivery {
    var title: String {
        switch self {
        case .send: L10n.agentPromptDeliverySend
        case .insert: L10n.agentPromptDeliveryInsert
        }
    }
}

/// Choosing a space shows its `NOCTIS_CONNECT_SPACE` line, with Copy; it changes no setting.
private struct ConnectSpaceControl: View {
    @Bindable var model: SettingsModel
    let title: (ConnectTargetRow) -> String

    var body: some View {
        let targets = model.snapshot.agent.connectTargets
        let selected = targets.firstIndex { $0.key == model.connectTarget }
            ?? min(Int(model.snapshot.agent.connectTarget), max(targets.count - 1, 0))
        // Both rows as wide as the control, so their edges line up beside the name and below it.
        VStack(alignment: .leading, spacing: Spacing.standard) {
            Picker(L10n.agentClientsConnectSpace, selection: Binding { selected } set: { model.connectTarget = targets[$0].key }) {
                ForEach(targets.indices, id: \.self) { index in
                    Text(menuTitle(title(targets[index]))).tag(index)
                }
            }
            .buttonSizing(.flexible)
            .frame(idealWidth: Sizing.formField, maxWidth: .infinity)
            .help(targets.indices.contains(selected) ? title(targets[selected]) : "")
            if targets.indices.contains(selected) {
                let line = targets[selected].line
                HStack(spacing: Spacing.standard) {
                    Text(codeLine(line))
                        .help(line)
                        .codeText()
                        .foregroundStyle(ColorRole.text)
                        .textSelection(.enabled)
                        .frame(maxWidth: .infinity, alignment: .leading)
                    Button(L10n.agentClientsCopy) {
                        NSPasteboard.general.clearContents()
                        NSPasteboard.general.setString(line, forType: .string)
                    }
                    .buttonStyle(.normal)
                }
            }
        }
    }
}

extension ExtensionSource {
    var title: String {
        switch self {
        case .store: L10n.extensionsSourceStore
        case .file: L10n.extensionsSourceFile
        case .safari: L10n.extensionsSourceSafari
        }
    }
}

extension ExtensionRow {
    var icon: Image? {
        guard let iconPng, let data = Data(base64Encoded: iconPng), let image = NSImage(data: data) else { return nil }
        return Image(nsImage: image)
    }
}

private struct KindCell: Identifiable {
    let id: Int
    let kind: PermissionKind
}

extension PermissionKind {
    /// Agent actions are kept per space, so their title names it.
    func title(space: String) -> String {
        switch self {
        case .notifications: L10n.privacyPermissionNotifications
        case .camera: L10n.privacyPermissionCamera
        case .microphone: L10n.privacyPermissionMicrophone
        case .geolocation: L10n.privacyPermissionLocation
        case .agentActions: L10n.privacyPermissionAgentActionsInSpace(space: space)
        case .popups: L10n.privacyPermissionPopups
        case .insecureHttp: L10n.privacyPermissionInsecureHttp
        }
    }
}

private struct SiteOrderControl: View {
    @Bindable var model: SettingsModel

    var body: some View {
        HStack(spacing: Spacing.standard) {
            Picker(L10n.privacySortBy, selection: $model.siteOrder) {
                Text(L10n.privacyColumnSite).tag(SiteOrder.site)
                Text(L10n.privacyColumnLastUsed).tag(SiteOrder.lastUsed)
            }
            .labelsHidden()
            .fixedSize()
            IconButton(L10n.privacySortReverse, symbol: "arrow.up.arrow.down", isOn: model.siteOrderReversed) {
                model.siteOrderReversed.toggle()
            }
        }
    }
}
