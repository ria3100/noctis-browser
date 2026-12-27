// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Generated from src/swift_ui/contract.rs by `cargo test`; do not edit.

import Foundation

nonisolated public struct WindowGlassValues: Codable, Hashable, Sendable {
    public var light: WindowGlassTheme
    public var dark: WindowGlassTheme

    public init(light: WindowGlassTheme, dark: WindowGlassTheme) {
        self.light = light
        self.dark = dark
    }
}

nonisolated public struct WindowGlassTheme: Codable, Hashable, Sendable {
    public var active: WindowGlassState
    public var inactive: WindowGlassState
    public var opaqueWhite: Double

    public init(active: WindowGlassState, inactive: WindowGlassState, opaqueWhite: Double) {
        self.active = active
        self.inactive = inactive
        self.opaqueWhite = opaqueWhite
    }
}

nonisolated public struct WindowGlassState: Codable, Hashable, Sendable {
    public var layer: Double
    public var increasedContrastLayer: Double
    public var panel: Double

    public init(layer: Double, increasedContrastLayer: Double, panel: Double) {
        self.layer = layer
        self.increasedContrastLayer = increasedContrastLayer
        self.panel = panel
    }
}

nonisolated public struct LanguageChoice: Codable, Hashable, Sendable {
    public var code: String
    public var name: String

    public init(code: String, name: String) {
        self.code = code
        self.name = name
    }
}

nonisolated public struct GeneralSnapshot: Codable, Hashable, Sendable {
    public var isDefaultBrowser: Bool
    public var languageEditable: Bool
    public var chosenLanguage: String?
    public var languages: [LanguageChoice]
    public var restartNeeded: Bool
    public var closeWindowShortcut: Bool

    public init(isDefaultBrowser: Bool, languageEditable: Bool, chosenLanguage: String?, languages: [LanguageChoice], restartNeeded: Bool, closeWindowShortcut: Bool) {
        self.isDefaultBrowser = isDefaultBrowser
        self.languageEditable = languageEditable
        self.chosenLanguage = chosenLanguage
        self.languages = languages
        self.restartNeeded = restartNeeded
        self.closeWindowShortcut = closeWindowShortcut
    }
}

nonisolated public struct AppearanceSnapshot: Codable, Hashable, Sendable {
    public var theme: ThemeChoice

    public init(theme: ThemeChoice) {
        self.theme = theme
    }
}

nonisolated public struct TabsSnapshot: Codable, Hashable, Sendable {
    public var sleepMinutes: UInt64
    public var sleepChoices: [UInt64]
    public var siteStacks: Bool
    public var neverStacked: [String]
    public var newTabOpensAgent: Bool

    public init(sleepMinutes: UInt64, sleepChoices: [UInt64], siteStacks: Bool, neverStacked: [String], newTabOpensAgent: Bool) {
        self.sleepMinutes = sleepMinutes
        self.sleepChoices = sleepChoices
        self.siteStacks = siteStacks
        self.neverStacked = neverStacked
        self.newTabOpensAgent = newTabOpensAgent
    }
}

nonisolated public struct SearchEngineChoice: Codable, Hashable, Sendable {
    public var key: String
    public var name: String

    public init(key: String, name: String) {
        self.key = key
        self.name = name
    }
}

nonisolated public struct ModelChoice: Codable, Hashable, Sendable {
    public var id: String
    public var name: String

    public init(id: String, name: String) {
        self.id = id
        self.name = name
    }
}

nonisolated public struct SiteZoom: Codable, Hashable, Sendable {
    public var host: String
    public var zoom: Double

    public init(host: String, zoom: Double) {
        self.host = host
        self.zoom = zoom
    }
}

nonisolated public struct BrowsingSnapshot: Codable, Hashable, Sendable {
    public var searchEngines: [SearchEngineChoice]
    public var searchEngine: String
    public var searchSuggestions: Bool
    public var downloadFolder: String
    public var askWhereToSave: Bool
    public var translationEngine: TranslationEngineChoice
    public var translationModels: [ModelChoice]
    public var translationModel: String
    public var zoomLevels: [Double]
    public var defaultZoom: Double
    public var siteZooms: [SiteZoom]
    public var autoPictureInPicture: Bool

    public init(searchEngines: [SearchEngineChoice], searchEngine: String, searchSuggestions: Bool, downloadFolder: String, askWhereToSave: Bool, translationEngine: TranslationEngineChoice, translationModels: [ModelChoice], translationModel: String, zoomLevels: [Double], defaultZoom: Double, siteZooms: [SiteZoom], autoPictureInPicture: Bool) {
        self.searchEngines = searchEngines
        self.searchEngine = searchEngine
        self.searchSuggestions = searchSuggestions
        self.downloadFolder = downloadFolder
        self.askWhereToSave = askWhereToSave
        self.translationEngine = translationEngine
        self.translationModels = translationModels
        self.translationModel = translationModel
        self.zoomLevels = zoomLevels
        self.defaultZoom = defaultZoom
        self.siteZooms = siteZooms
        self.autoPictureInPicture = autoPictureInPicture
    }
}

nonisolated public struct TerminalSnapshot: Codable, Hashable, Sendable {
    public var enabled: Bool
    public var theme: TerminalThemeChoice
    public var themeName: String
    public var fontFamily: String
    public var fontSize: UInt32
    public var fontSizes: [UInt32]
    public var scrollbackMegabytes: UInt32
    public var scrollbackSizes: [UInt32]
    public var optionAsMeta: Bool
    public var notifyFinished: Bool
    public var restoreContent: Bool
    public var preventSleep: Bool

    public init(enabled: Bool, theme: TerminalThemeChoice, themeName: String, fontFamily: String, fontSize: UInt32, fontSizes: [UInt32], scrollbackMegabytes: UInt32, scrollbackSizes: [UInt32], optionAsMeta: Bool, notifyFinished: Bool, restoreContent: Bool, preventSleep: Bool) {
        self.enabled = enabled
        self.theme = theme
        self.themeName = themeName
        self.fontFamily = fontFamily
        self.fontSize = fontSize
        self.fontSizes = fontSizes
        self.scrollbackMegabytes = scrollbackMegabytes
        self.scrollbackSizes = scrollbackSizes
        self.optionAsMeta = optionAsMeta
        self.notifyFinished = notifyFinished
        self.restoreContent = restoreContent
        self.preventSleep = preventSleep
    }
}

nonisolated public struct UnblockedSite: Codable, Hashable, Sendable {
    public var profile: String
    public var profileName: String?
    public var domain: String

    public init(profile: String, profileName: String?, domain: String) {
        self.profile = profile
        self.profileName = profileName
        self.domain = domain
    }
}

nonisolated public struct FilterListStatus: Codable, Hashable, Sendable {
    public var name: String
    public var updated: String?
    public var downloading: Bool
    public var failed: Bool

    public init(name: String, updated: String?, downloading: Bool, failed: Bool) {
        self.name = name
        self.updated = updated
        self.downloading = downloading
        self.failed = failed
    }
}

nonisolated public struct PrivacySnapshot: Codable, Hashable, Sendable {
    public var contentBlocking: Bool
    public var cookieConsent: Bool
    public var httpsOnly: Bool
    public var unblocked: [UnblockedSite]
    public var filterLists: [FilterListStatus]
    public var filterListsUpdated: String?
    public var filterListsDownloading: Bool

    public init(contentBlocking: Bool, cookieConsent: Bool, httpsOnly: Bool, unblocked: [UnblockedSite], filterLists: [FilterListStatus], filterListsUpdated: String?, filterListsDownloading: Bool) {
        self.contentBlocking = contentBlocking
        self.cookieConsent = cookieConsent
        self.httpsOnly = httpsOnly
        self.unblocked = unblocked
        self.filterLists = filterLists
        self.filterListsUpdated = filterListsUpdated
        self.filterListsDownloading = filterListsDownloading
    }
}

nonisolated public struct SpaceChoice: Codable, Hashable, Sendable {
    public var id: String
    public var label: String

    public init(id: String, label: String) {
        self.id = id
        self.label = label
    }
}

nonisolated public struct ConnectTargetRow: Codable, Hashable, Sendable {
    public var key: String
    public var target: ConnectTargetKind
    public var line: String

    public init(key: String, target: ConnectTargetKind, line: String) {
        self.key = key
        self.target = target
        self.line = line
    }
}

nonisolated public struct AgentClientRow: Codable, Hashable, Sendable {
    public var key: String
    public var title: String
    public var location: String
    public var state: AgentClientState

    public init(key: String, title: String, location: String, state: AgentClientState) {
        self.key = key
        self.title = title
        self.location = location
        self.state = state
    }
}

nonisolated public struct ApprovedClientRow: Codable, Hashable, Sendable {
    public var key: String
    public var name: String
    public var path: String
    public var space: String
    public var spaceLabel: String?

    public init(key: String, name: String, path: String, space: String, spaceLabel: String?) {
        self.key = key
        self.name = name
        self.path = path
        self.space = space
        self.spaceLabel = spaceLabel
    }
}

nonisolated public struct QuickPromptRow: Codable, Hashable, Sendable {
    public var id: String
    public var name: String
    public var text: String
    public var target: QuickPromptTarget
    public var delivery: QuickPromptDelivery

    public init(id: String, name: String, text: String, target: QuickPromptTarget, delivery: QuickPromptDelivery) {
        self.id = id
        self.name = name
        self.text = text
        self.target = target
        self.delivery = delivery
    }
}

nonisolated public struct RecipeRow: Codable, Hashable, Sendable {
    public var id: String
    public var name: String
    public var prompt: String
    public var spaceLabel: String?
    public var agent: String
    public var schedule: RecipeSchedule
    public var asksVariables: Bool

    public init(id: String, name: String, prompt: String, spaceLabel: String?, agent: String, schedule: RecipeSchedule, asksVariables: Bool) {
        self.id = id
        self.name = name
        self.prompt = prompt
        self.spaceLabel = spaceLabel
        self.agent = agent
        self.schedule = schedule
        self.asksVariables = asksVariables
    }
}

nonisolated public struct AgentSettingsSnapshot: Codable, Hashable, Sendable {
    public var confirmsRiskyOnly: Bool
    public var connectionsAllowed: Bool
    public var spaces: [SpaceChoice]
    public var defaultSpace: String
    public var connectTargets: [ConnectTargetRow]
    public var connectTarget: UInt32
    public var testBuild: Bool
    public var clients: [AgentClientRow]
    public var approved: [ApprovedClientRow]
    public var prompts: [QuickPromptRow]
    public var recipes: [RecipeRow]

    public init(confirmsRiskyOnly: Bool, connectionsAllowed: Bool, spaces: [SpaceChoice], defaultSpace: String, connectTargets: [ConnectTargetRow], connectTarget: UInt32, testBuild: Bool, clients: [AgentClientRow], approved: [ApprovedClientRow], prompts: [QuickPromptRow], recipes: [RecipeRow]) {
        self.confirmsRiskyOnly = confirmsRiskyOnly
        self.connectionsAllowed = connectionsAllowed
        self.spaces = spaces
        self.defaultSpace = defaultSpace
        self.connectTargets = connectTargets
        self.connectTarget = connectTarget
        self.testBuild = testBuild
        self.clients = clients
        self.approved = approved
        self.prompts = prompts
        self.recipes = recipes
    }
}

nonisolated public struct HeldExtensionUpdate: Codable, Hashable, Sendable {
    public var version: String
    public var sites: [String]
    public var permissions: [String]

    public init(version: String, sites: [String], permissions: [String]) {
        self.version = version
        self.sites = sites
        self.permissions = permissions
    }
}

nonisolated public struct ExtensionRow: Codable, Hashable, Sendable {
    public var id: String
    public var name: String?
    public var version: String
    public var description: String?
    public var iconPng: String?
    public var source: ExtensionSource
    public var loadError: String?
    public var unsupported: [String]
    public var heldUpdate: HeldExtensionUpdate?
    public var profiles: ExtensionProfiles
    public var inPrivate: Bool
    public var allowedSites: [String]?
    public var pinned: Bool
    public var hasOptions: Bool

    public init(id: String, name: String?, version: String, description: String?, iconPng: String?, source: ExtensionSource, loadError: String?, unsupported: [String], heldUpdate: HeldExtensionUpdate?, profiles: ExtensionProfiles, inPrivate: Bool, allowedSites: [String]?, pinned: Bool, hasOptions: Bool) {
        self.id = id
        self.name = name
        self.version = version
        self.description = description
        self.iconPng = iconPng
        self.source = source
        self.loadError = loadError
        self.unsupported = unsupported
        self.heldUpdate = heldUpdate
        self.profiles = profiles
        self.inPrivate = inPrivate
        self.allowedSites = allowedSites
        self.pinned = pinned
        self.hasOptions = hasOptions
    }
}

nonisolated public struct TourImportSource: Codable, Hashable, Sendable {
    public var name: String

    public init(name: String) {
        self.name = name
    }
}

nonisolated public struct TourChatAgent: Codable, Hashable, Sendable {
    public var title: String
    public var found: Bool?

    public init(title: String, found: Bool?) {
        self.title = title
        self.found = found
    }
}

nonisolated public struct TourClient: Codable, Hashable, Sendable {
    public var key: String
    public var title: String
    public var location: String
    public var registered: Bool

    public init(key: String, title: String, location: String, registered: Bool) {
        self.key = key
        self.title = title
        self.location = location
        self.registered = registered
    }
}

nonisolated public struct TourSnapshot: Codable, Hashable, Sendable {
    public var first: Bool
    public var step: UInt32
    public var steps: UInt32
    public var sources: [TourImportSource]
    public var profiles: [String]
    public var importStatus: TourImportStatus?
    public var theme: ThemeChoice
    public var engines: [SearchEngineChoice]
    public var engine: String
    public var contentBlocking: Bool
    public var cookieConsent: Bool
    public var chatAgents: [TourChatAgent]
    public var clients: [TourClient]
    public var testBuild: Bool
    public var terminalEnabled: Bool

    public init(first: Bool, step: UInt32, steps: UInt32, sources: [TourImportSource], profiles: [String], importStatus: TourImportStatus?, theme: ThemeChoice, engines: [SearchEngineChoice], engine: String, contentBlocking: Bool, cookieConsent: Bool, chatAgents: [TourChatAgent], clients: [TourClient], testBuild: Bool, terminalEnabled: Bool) {
        self.first = first
        self.step = step
        self.steps = steps
        self.sources = sources
        self.profiles = profiles
        self.importStatus = importStatus
        self.theme = theme
        self.engines = engines
        self.engine = engine
        self.contentBlocking = contentBlocking
        self.cookieConsent = cookieConsent
        self.chatAgents = chatAgents
        self.clients = clients
        self.testBuild = testBuild
        self.terminalEnabled = terminalEnabled
    }
}

nonisolated public struct LibraryRow: Codable, Hashable, Sendable {
    public var url: String
    public var title: String
    public var time: Int64
    public var pages: UInt32?

    public init(url: String, title: String, time: Int64, pages: UInt32?) {
        self.url = url
        self.title = title
        self.time = time
        self.pages = pages
    }
}

nonisolated public struct LibrarySnapshot: Codable, Hashable, Sendable {
    public var kind: LibraryKind
    public var rows: [LibraryRow]
    public var grouped: Bool
    public var period: HistoryPeriod
    public var complete: Bool
    public var generation: UInt64
    public var shown: UInt64
    public var locale: String
    public var columns: String?

    public init(kind: LibraryKind, rows: [LibraryRow], grouped: Bool, period: HistoryPeriod, complete: Bool, generation: UInt64, shown: UInt64, locale: String, columns: String?) {
        self.kind = kind
        self.rows = rows
        self.grouped = grouped
        self.period = period
        self.complete = complete
        self.generation = generation
        self.shown = shown
        self.locale = locale
        self.columns = columns
    }
}

nonisolated public struct NewTabShortcut: Codable, Hashable, Sendable {
    public var title: String
    public var url: String
    public var icon: String?

    public init(title: String, url: String, icon: String?) {
        self.title = title
        self.url = url
        self.icon = icon
    }
}

nonisolated public struct NewTabClosedTab: Codable, Hashable, Sendable {
    public var closed: UInt64
    public var title: String
    public var url: String
    public var time: String
    public var icon: String?

    public init(closed: UInt64, title: String, url: String, time: String, icon: String?) {
        self.closed = closed
        self.title = title
        self.url = url
        self.time = time
        self.icon = icon
    }
}

nonisolated public struct SheetRadio: Codable, Hashable, Sendable {
    public var title: String
    public var enabled: Bool

    public init(title: String, enabled: Bool) {
        self.title = title
        self.enabled = enabled
    }
}

nonisolated public struct SheetRadioGroup: Codable, Hashable, Sendable {
    public var options: [SheetRadio]
    public var selected: UInt32

    public init(options: [SheetRadio], selected: UInt32) {
        self.options = options
        self.selected = selected
    }
}

nonisolated public struct SheetCondition: Codable, Hashable, Sendable {
    public var item: UInt32
    public var selected: [UInt32]

    public init(item: UInt32, selected: [UInt32]) {
        self.item = item
        self.selected = selected
    }
}

nonisolated public struct SheetButton: Codable, Hashable, Sendable {
    public var choice: UInt32
    public var title: String
    public var destructive: Bool

    public init(choice: UInt32, title: String, destructive: Bool) {
        self.choice = choice
        self.title = title
        self.destructive = destructive
    }
}

nonisolated public struct SheetKeys: Codable, Hashable, Sendable {
    public var onReturn: UInt32?
    public var onEscape: UInt32
    public var focus: UInt32

    public init(onReturn: UInt32?, onEscape: UInt32, focus: UInt32) {
        self.onReturn = onReturn
        self.onEscape = onEscape
        self.focus = focus
    }
}

nonisolated public struct Sheet: Codable, Hashable, Sendable {
    public var request: UInt64
    public var title: String
    public var message: String
    public var lines: [String]
    public var code: Bool
    public var buttons: [SheetButton]
    public var keys: SheetKeys
    public var checkbox: String?
    public var items: [SheetItem]
    public var columns: Bool
    public var focusField: UInt32
    public var room: Double
    public var icon: String?
    public var helps: [SheetHelp]
    public var live: SheetState?

    public init(request: UInt64, title: String, message: String, lines: [String], code: Bool, buttons: [SheetButton], keys: SheetKeys, checkbox: String?, items: [SheetItem], columns: Bool, focusField: UInt32, room: Double, icon: String?, helps: [SheetHelp], live: SheetState?) {
        self.request = request
        self.title = title
        self.message = message
        self.lines = lines
        self.code = code
        self.buttons = buttons
        self.keys = keys
        self.checkbox = checkbox
        self.items = items
        self.columns = columns
        self.focusField = focusField
        self.room = room
        self.icon = icon
        self.helps = helps
        self.live = live
    }
}

nonisolated public struct SheetHelp: Codable, Hashable, Sendable {
    public var item: UInt32
    public var label: String
    public var text: String

    public init(item: UInt32, label: String, text: String) {
        self.item = item
        self.label = label
        self.text = text
    }
}

nonisolated public struct SheetValue: Codable, Hashable, Sendable {
    public var item: UInt32
    public var value: String

    public init(item: UInt32, value: String) {
        self.item = item
        self.value = value
    }
}

nonisolated public struct SheetState: Codable, Hashable, Sendable {
    public var set: [SheetValue]
    public var errors: [SheetValue]
    public var hidden: [UInt32]
    public var canConfirm: Bool
    public var focus: UInt32?

    public init(set: [SheetValue], errors: [SheetValue], hidden: [UInt32], canConfirm: Bool, focus: UInt32?) {
        self.set = set
        self.errors = errors
        self.hidden = hidden
        self.canConfirm = canConfirm
        self.focus = focus
    }
}

nonisolated public struct NewTabSnapshot: Codable, Hashable, Sendable {
    public var tab: UInt64
    public var engine: String
    public var hasSpace: Bool
    public var shortcuts: [NewTabShortcut]
    public var canAdd: Bool
    public var closed: [NewTabClosedTab]

    public init(tab: UInt64, engine: String, hasSpace: Bool, shortcuts: [NewTabShortcut], canAdd: Bool, closed: [NewTabClosedTab]) {
        self.tab = tab
        self.engine = engine
        self.hasSpace = hasSpace
        self.shortcuts = shortcuts
        self.canAdd = canAdd
        self.closed = closed
    }
}

nonisolated public struct SidebarTab: Codable, Hashable, Sendable {
    public var id: UInt64
    public var label: String
    public var active: Bool
    public var icon: UInt64
    public var pinned: Bool
    public var busy: Bool
    public var muted: Bool
    public var playing: Bool
    public var indent: Double

    public init(id: UInt64, label: String, active: Bool, icon: UInt64, pinned: Bool, busy: Bool, muted: Bool, playing: Bool, indent: Double) {
        self.id = id
        self.label = label
        self.active = active
        self.icon = icon
        self.pinned = pinned
        self.busy = busy
        self.muted = muted
        self.playing = playing
        self.indent = indent
    }
}

nonisolated public struct SidebarIcon: Codable, Hashable, Sendable {
    public var key: UInt64
    public var png: String

    public init(key: UInt64, png: String) {
        self.key = key
        self.png = png
    }
}

nonisolated public struct SidebarSnapshot: Codable, Hashable, Sendable {
    public var seq: UInt64
    public var rows: [SidebarRow]
    public var tabs: [SidebarTab]
    public var icons: [SidebarIcon]
    public var compact: Bool

    public init(seq: UInt64, rows: [SidebarRow], tabs: [SidebarTab], icons: [SidebarIcon], compact: Bool) {
        self.seq = seq
        self.rows = rows
        self.tabs = tabs
        self.icons = icons
        self.compact = compact
    }
}

nonisolated public struct SidebarTabsChange: Codable, Hashable, Sendable {
    public var seq: UInt64
    public var tabs: [SidebarTab]
    public var icons: [SidebarIcon]

    public init(seq: UInt64, tabs: [SidebarTab], icons: [SidebarIcon]) {
        self.seq = seq
        self.tabs = tabs
        self.icons = icons
    }
}

nonisolated public struct PermissionDefaultRow: Codable, Hashable, Sendable {
    public var permission: PermissionKind
    public var deny: Bool

    public init(permission: PermissionKind, deny: Bool) {
        self.permission = permission
        self.deny = deny
    }
}

nonisolated public struct SitePermissionRow: Codable, Hashable, Sendable {
    public var origin: String
    public var lastUsed: Int64?
    public var lastUsedText: String?
    public var choices: [PermissionChoice]

    public init(origin: String, lastUsed: Int64?, lastUsedText: String?, choices: [PermissionChoice]) {
        self.origin = origin
        self.lastUsed = lastUsed
        self.lastUsedText = lastUsedText
        self.choices = choices
    }
}

nonisolated public struct SitePermissionsSnapshot: Codable, Hashable, Sendable {
    public var defaults: [PermissionDefaultRow]
    public var spaces: [SpaceChoice]
    public var space: String
    public var spaceName: String
    public var kinds: [PermissionKind]
    public var sites: [SitePermissionRow]

    public init(defaults: [PermissionDefaultRow], spaces: [SpaceChoice], space: String, spaceName: String, kinds: [PermissionKind], sites: [SitePermissionRow]) {
        self.defaults = defaults
        self.spaces = spaces
        self.space = space
        self.spaceName = spaceName
        self.kinds = kinds
        self.sites = sites
    }
}

nonisolated public struct SafariExtension: Codable, Hashable, Sendable {
    public var name: String
    public var path: String

    public init(name: String, path: String) {
        self.name = name
        self.path = path
    }
}

nonisolated public struct ExtensionsSnapshot: Codable, Hashable, Sendable {
    public var extensions: [ExtensionRow]
    public var safari: [SafariExtension]

    public init(extensions: [ExtensionRow], safari: [SafariExtension]) {
        self.extensions = extensions
        self.safari = safari
    }
}

nonisolated public struct SettingsReveal: Codable, Hashable, Sendable {
    public var section: String
    public var nonce: UInt64

    public init(section: String, nonce: UInt64) {
        self.section = section
        self.nonce = nonce
    }
}

nonisolated public struct SettingsSnapshot: Codable, Hashable, Sendable {
    public var pane: SettingsPane
    public var nav: SettingsNav
    public var coveredTop: Double
    public var opening: UInt64
    public var reveal: SettingsReveal?
    public var general: GeneralSnapshot
    public var appearance: AppearanceSnapshot
    public var tabs: TabsSnapshot
    public var browsing: BrowsingSnapshot
    public var terminal: TerminalSnapshot
    public var privacy: PrivacySnapshot
    public var agent: AgentSettingsSnapshot
    public var extensions: ExtensionsSnapshot
    public var sitePermissions: SitePermissionsSnapshot

    public init(pane: SettingsPane, nav: SettingsNav, coveredTop: Double, opening: UInt64, reveal: SettingsReveal?, general: GeneralSnapshot, appearance: AppearanceSnapshot, tabs: TabsSnapshot, browsing: BrowsingSnapshot, terminal: TerminalSnapshot, privacy: PrivacySnapshot, agent: AgentSettingsSnapshot, extensions: ExtensionsSnapshot, sitePermissions: SitePermissionsSnapshot) {
        self.pane = pane
        self.nav = nav
        self.coveredTop = coveredTop
        self.opening = opening
        self.reveal = reveal
        self.general = general
        self.appearance = appearance
        self.tabs = tabs
        self.browsing = browsing
        self.terminal = terminal
        self.privacy = privacy
        self.agent = agent
        self.extensions = extensions
        self.sitePermissions = sitePermissions
    }
}

nonisolated public struct SwitcherRow: Codable, Hashable, Sendable {
    public var id: UInt64
    public var title: String
    public var icon: String?

    public init(id: UInt64, title: String, icon: String?) {
        self.id = id
        self.title = title
        self.icon = icon
    }
}

nonisolated public struct SwitcherSnapshot: Codable, Hashable, Sendable {
    public var rows: [SwitcherRow]
    public var selected: UInt64
    public var maxRows: UInt32

    public init(rows: [SwitcherRow], selected: UInt64, maxRows: UInt32) {
        self.rows = rows
        self.selected = selected
        self.maxRows = maxRows
    }
}

nonisolated public struct FindBarSnapshot: Codable, Hashable, Sendable {
    public var query: String
    public var revision: UInt64
    public var count: String
    public var caseSensitive: Bool

    public init(query: String, revision: UInt64, count: String, caseSensitive: Bool) {
        self.query = query
        self.revision = revision
        self.count = count
        self.caseSensitive = caseSensitive
    }
}

nonisolated public struct DownloadRingSnapshot: Codable, Hashable, Sendable {
    public var fraction: Double?

    public init(fraction: Double?) {
        self.fraction = fraction
    }
}

nonisolated public struct DownloadRow: Codable, Hashable, Sendable {
    public var id: UInt64
    public var name: String
    public var status: String
    public var icon: String?
    public var dimmed: Bool
    public var canOpen: Bool
    public var running: Bool
    public var fraction: Double?
    public var controls: [DownloadControl]

    public init(id: UInt64, name: String, status: String, icon: String?, dimmed: Bool, canOpen: Bool, running: Bool, fraction: Double?, controls: [DownloadControl]) {
        self.id = id
        self.name = name
        self.status = status
        self.icon = icon
        self.dimmed = dimmed
        self.canOpen = canOpen
        self.running = running
        self.fraction = fraction
        self.controls = controls
    }
}

nonisolated public struct DownloadsSnapshot: Codable, Hashable, Sendable {
    public var rows: [DownloadRow]

    public init(rows: [DownloadRow]) {
        self.rows = rows
    }
}

nonisolated public struct ChatChip: Codable, Hashable, Sendable {
    public var key: UInt64
    public var title: String
    public var tooltip: String

    public init(key: UInt64, title: String, tooltip: String) {
        self.key = key
        self.title = title
        self.tooltip = tooltip
    }
}

nonisolated public struct ChatHeaderSnapshot: Codable, Hashable, Sendable {
    public var title: String
    public var empty: Bool
    public var hiddenTabs: String?

    public init(title: String, empty: Bool, hiddenTabs: String?) {
        self.title = title
        self.empty = empty
        self.hiddenTabs = hiddenTabs
    }
}

nonisolated public struct ChatComposerSnapshot: Codable, Hashable, Sendable {
    public var session: UInt64?
    public var readOnly: Bool
    public var busy: Bool
    public var hasText: Bool
    public var chips: [ChatChip]

    public init(session: UInt64?, readOnly: Bool, busy: Bool, hasText: Bool, chips: [ChatChip]) {
        self.session = session
        self.readOnly = readOnly
        self.busy = busy
        self.hasText = hasText
        self.chips = chips
    }
}

nonisolated public struct ApprovalBarSnapshot: Codable, Hashable, Sendable {
    public var shown: UInt64
    public var text: String
    public var perSite: Bool
    public var cutOff: Bool
    public var armed: Bool
    public var stacked: Bool
    public var column: Bool
    public var maxLines: UInt32

    public init(shown: UInt64, text: String, perSite: Bool, cutOff: Bool, armed: Bool, stacked: Bool, column: Bool, maxLines: UInt32) {
        self.shown = shown
        self.text = text
        self.perSite = perSite
        self.cutOff = cutOff
        self.armed = armed
        self.stacked = stacked
        self.column = column
        self.maxLines = maxLines
    }
}

nonisolated public struct PeekControlsSnapshot: Codable, Hashable, Sendable {
    public var height: Double

    public init(height: Double) {
        self.height = height
    }
}

nonisolated public struct ExplainSnapshot: Codable, Hashable, Sendable {
    public var text: String
    public var busy: Bool

    public init(text: String, busy: Bool) {
        self.text = text
        self.busy = busy
    }
}

nonisolated public struct TerminalStripItem: Codable, Hashable, Sendable {
    public var id: UInt64
    public var title: String
    public var tooltip: String
    public var selected: Bool
    public var working: Bool
    public var attention: Bool

    public init(id: UInt64, title: String, tooltip: String, selected: Bool, working: Bool, attention: Bool) {
        self.id = id
        self.title = title
        self.tooltip = tooltip
        self.selected = selected
        self.working = working
        self.attention = attention
    }
}

nonisolated public struct TerminalStripSnapshot: Codable, Hashable, Sendable {
    public var items: [TerminalStripItem]
    public var canAdd: Bool

    public init(items: [TerminalStripItem], canAdd: Bool) {
        self.items = items
        self.canAdd = canAdd
    }
}

nonisolated public struct ResponsiveDevice: Codable, Hashable, Sendable {
    public var label: String
    public var group: UInt32

    public init(label: String, group: UInt32) {
        self.label = label
        self.group = group
    }
}

nonisolated public struct ResponsiveSnapshot: Codable, Hashable, Sendable {
    public var tab: UInt64
    public var devices: [ResponsiveDevice]
    public var custom: String
    public var device: UInt32?
    public var width: String
    public var height: String
    public var scales: [String]
    public var scale: UInt32
    public var mobile: Bool

    public init(tab: UInt64, devices: [ResponsiveDevice], custom: String, device: UInt32?, width: String, height: String, scales: [String], scale: UInt32, mobile: Bool) {
        self.tab = tab
        self.devices = devices
        self.custom = custom
        self.device = device
        self.width = width
        self.height = height
        self.scales = scales
        self.scale = scale
        self.mobile = mobile
    }
}

nonisolated public struct LinkStatusSnapshot: Codable, Hashable, Sendable {
    public var text: String

    public init(text: String) {
        self.text = text
    }
}

nonisolated public struct NoticeSnapshot: Codable, Hashable, Sendable {
    public var symbol: String
    public var tone: NoticeTone
    public var text: String

    public init(symbol: String, tone: NoticeTone, text: String) {
        self.symbol = symbol
        self.tone = tone
        self.text = text
    }
}

nonisolated public struct PaletteRow: Codable, Hashable, Sendable {
    public var id: UInt64
    public var symbol: String
    public var title: String
    public var detail: String

    public init(id: UInt64, symbol: String, title: String, detail: String) {
        self.id = id
        self.symbol = symbol
        self.title = title
        self.detail = detail
    }
}

nonisolated public struct PaletteSnapshot: Codable, Hashable, Sendable {
    public var generation: UInt64
    public var query: String
    public var symbol: String
    public var rows: [PaletteRow]
    public var opensPages: Bool

    public init(generation: UInt64, query: String, symbol: String, rows: [PaletteRow], opensPages: Bool) {
        self.generation = generation
        self.query = query
        self.symbol = symbol
        self.rows = rows
        self.opensPages = opensPages
    }
}

nonisolated public struct SpaceStrip: Codable, Hashable, Sendable {
    public var dots: [StripDot]
    public var profile: String?
    public var profileLabel: String
    public var showsAdd: Bool
    public var shown: Bool

    public init(dots: [StripDot], profile: String?, profileLabel: String, showsAdd: Bool, shown: Bool) {
        self.dots = dots
        self.profile = profile
        self.profileLabel = profileLabel
        self.showsAdd = showsAdd
        self.shown = shown
    }
}

nonisolated public struct StripDot: Codable, Hashable, Sendable {
    public var key: String
    public var group: String
    public var profileDot: Bool
    public var label: String
    public var current: Bool
    public var mark: SidebarDot
    public var gap: Bool
    public var drags: Bool

    public init(key: String, group: String, profileDot: Bool, label: String, current: Bool, mark: SidebarDot, gap: Bool, drags: Bool) {
        self.key = key
        self.group = group
        self.profileDot = profileDot
        self.label = label
        self.current = current
        self.mark = mark
        self.gap = gap
        self.drags = drags
    }
}

nonisolated public struct ToolbarButtons: Codable, Hashable, Sendable {
    public var buttons: [ToolbarButton]
    public var spacing: Double

    public init(buttons: [ToolbarButton], spacing: Double) {
        self.buttons = buttons
        self.spacing = spacing
    }
}

nonisolated public struct ToolbarButton: Codable, Hashable, Sendable {
    public var id: String
    public var symbol: String?
    public var icon: String?
    public var label: String
    public var tooltip: String
    public var enabled: Bool
    public var on: Bool
    public var hidden: Bool
    public var spaceAfter: Double?

    public init(id: String, symbol: String?, icon: String?, label: String, tooltip: String, enabled: Bool, on: Bool, hidden: Bool, spaceAfter: Double?) {
        self.id = id
        self.symbol = symbol
        self.icon = icon
        self.label = label
        self.tooltip = tooltip
        self.enabled = enabled
        self.on = on
        self.hidden = hidden
        self.spaceAfter = spaceAfter
    }
}

nonisolated public struct AddressBar: Codable, Hashable, Sendable {
    public var security: AddressIcon?
    public var buttons: [AddressIcon]

    public init(security: AddressIcon?, buttons: [AddressIcon]) {
        self.security = security
        self.buttons = buttons
    }
}

nonisolated public struct AddressIcon: Codable, Hashable, Sendable {
    public var id: String
    public var symbol: String
    public var label: String
    public var tooltip: String
    public var tint: AddressTint

    public init(id: String, symbol: String, label: String, tooltip: String, tint: AddressTint) {
        self.id = id
        self.symbol = symbol
        self.label = label
        self.tooltip = tooltip
        self.tint = tint
    }
}

nonisolated public struct Suggestions: Codable, Hashable, Sendable {
    public var rows: [SuggestionRow]
    public var selected: UInt32?

    public init(rows: [SuggestionRow], selected: UInt32?) {
        self.rows = rows
        self.selected = selected
    }
}

nonisolated public struct SuggestionRow: Codable, Hashable, Sendable {
    public var symbol: String
    public var description: String
    public var title: String
    public var detail: String

    public init(symbol: String, description: String, title: String, detail: String) {
        self.symbol = symbol
        self.description = description
        self.title = title
        self.detail = detail
    }
}

nonisolated public struct PrivateNewTab: Codable, Hashable, Sendable {
    public var title: String
    public var compact: Bool

    public init(title: String, compact: Bool) {
        self.title = title
        self.compact = compact
    }
}

nonisolated public enum FindBarAction: Codable, Hashable, Sendable {
    case query(text: String)
    case next(backward: Bool)
    case toggleCase
    case close

    private enum CodingKeys: String, CodingKey {
        case type, backward, text
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "query":
            self = .query(text: try container.decode(String.self, forKey: .text))
        case "next":
            self = .next(backward: try container.decode(Bool.self, forKey: .backward))
        case "toggleCase":
            self = .toggleCase
        case "close":
            self = .close
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .query(text):
            try container.encode("query", forKey: .type)
            try container.encode(text, forKey: .text)
        case let .next(backward):
            try container.encode("next", forKey: .type)
            try container.encode(backward, forKey: .backward)
        case .toggleCase:
            try container.encode("toggleCase", forKey: .type)
        case .close:
            try container.encode("close", forKey: .type)
        }
    }
}

nonisolated public enum DownloadControl: Codable, Hashable, Sendable {
    case open
    case reveal
    case cancel
    case pause
    case resume
    case retry

    private enum CodingKeys: String, CodingKey {
        case type
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "open":
            self = .open
        case "reveal":
            self = .reveal
        case "cancel":
            self = .cancel
        case "pause":
            self = .pause
        case "resume":
            self = .resume
        case "retry":
            self = .retry
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .open:
            try container.encode("open", forKey: .type)
        case .reveal:
            try container.encode("reveal", forKey: .type)
        case .cancel:
            try container.encode("cancel", forKey: .type)
        case .pause:
            try container.encode("pause", forKey: .type)
        case .resume:
            try container.encode("resume", forKey: .type)
        case .retry:
            try container.encode("retry", forKey: .type)
        }
    }
}

nonisolated public enum DownloadsAction: Codable, Hashable, Sendable {
    case press(id: UInt64, control: DownloadControl)
    case showAll
    case resized(height: Double)

    private enum CodingKeys: String, CodingKey {
        case type, control, height, id
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "press":
            self = .press(id: try container.decode(UInt64.self, forKey: .id), control: try container.decode(DownloadControl.self, forKey: .control))
        case "showAll":
            self = .showAll
        case "resized":
            self = .resized(height: try container.decode(Double.self, forKey: .height))
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .press(id, control):
            try container.encode("press", forKey: .type)
            try container.encode(id, forKey: .id)
            try container.encode(control, forKey: .control)
        case .showAll:
            try container.encode("showAll", forKey: .type)
        case let .resized(height):
            try container.encode("resized", forKey: .type)
            try container.encode(height, forKey: .height)
        }
    }
}

nonisolated public enum ChatMenu: Codable, Hashable, Sendable {
    case sessions
    case newChat
    case hiddenTabs
    case more
    case attach

    private enum CodingKeys: String, CodingKey {
        case type
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "sessions":
            self = .sessions
        case "newChat":
            self = .newChat
        case "hiddenTabs":
            self = .hiddenTabs
        case "more":
            self = .more
        case "attach":
            self = .attach
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .sessions:
            try container.encode("sessions", forKey: .type)
        case .newChat:
            try container.encode("newChat", forKey: .type)
        case .hiddenTabs:
            try container.encode("hiddenTabs", forKey: .type)
        case .more:
            try container.encode("more", forKey: .type)
        case .attach:
            try container.encode("attach", forKey: .type)
        }
    }
}

nonisolated public enum ChatAction: Codable, Hashable, Sendable {
    case menu(menu: ChatMenu, x: Double, y: Double)
    case send(session: UInt64?)
    case stop(session: UInt64)
    case detach(key: UInt64)

    private enum CodingKeys: String, CodingKey {
        case type, key, menu, session, x, y
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "menu":
            self = .menu(menu: try container.decode(ChatMenu.self, forKey: .menu), x: try container.decode(Double.self, forKey: .x), y: try container.decode(Double.self, forKey: .y))
        case "send":
            self = .send(session: try container.decodeIfPresent(UInt64.self, forKey: .session))
        case "stop":
            self = .stop(session: try container.decode(UInt64.self, forKey: .session))
        case "detach":
            self = .detach(key: try container.decode(UInt64.self, forKey: .key))
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .menu(menu, x, y):
            try container.encode("menu", forKey: .type)
            try container.encode(menu, forKey: .menu)
            try container.encode(x, forKey: .x)
            try container.encode(y, forKey: .y)
        case let .send(session):
            try container.encode("send", forKey: .type)
            try container.encodeIfPresent(session, forKey: .session)
        case let .stop(session):
            try container.encode("stop", forKey: .type)
            try container.encode(session, forKey: .session)
        case let .detach(key):
            try container.encode("detach", forKey: .type)
            try container.encode(key, forKey: .key)
        }
    }
}

nonisolated public enum ApprovalChoice: Codable, Hashable, Sendable {
    case deny
    case allow
    case read

    private enum CodingKeys: String, CodingKey {
        case type
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "deny":
            self = .deny
        case "allow":
            self = .allow
        case "read":
            self = .read
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .deny:
            try container.encode("deny", forKey: .type)
        case .allow:
            try container.encode("allow", forKey: .type)
        case .read:
            try container.encode("read", forKey: .type)
        }
    }
}

nonisolated public enum ApprovalAction: Codable, Hashable, Sendable {
    case press(shown: UInt64, choice: ApprovalChoice)
    case fit(shown: UInt64, width: Double, height: Double, fits: Bool)

    private enum CodingKeys: String, CodingKey {
        case type, choice, fits, height, shown, width
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "press":
            self = .press(shown: try container.decode(UInt64.self, forKey: .shown), choice: try container.decode(ApprovalChoice.self, forKey: .choice))
        case "fit":
            self = .fit(shown: try container.decode(UInt64.self, forKey: .shown), width: try container.decode(Double.self, forKey: .width), height: try container.decode(Double.self, forKey: .height), fits: try container.decode(Bool.self, forKey: .fits))
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .press(shown, choice):
            try container.encode("press", forKey: .type)
            try container.encode(shown, forKey: .shown)
            try container.encode(choice, forKey: .choice)
        case let .fit(shown, width, height, fits):
            try container.encode("fit", forKey: .type)
            try container.encode(shown, forKey: .shown)
            try container.encode(width, forKey: .width)
            try container.encode(height, forKey: .height)
            try container.encode(fits, forKey: .fits)
        }
    }
}

nonisolated public enum PeekAction: Codable, Hashable, Sendable {
    case openInTab
    case close

    private enum CodingKeys: String, CodingKey {
        case type
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "openInTab":
            self = .openInTab
        case "close":
            self = .close
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .openInTab:
            try container.encode("openInTab", forKey: .type)
        case .close:
            try container.encode("close", forKey: .type)
        }
    }
}

nonisolated public enum ExplainAction: Codable, Hashable, Sendable {
    case continueInChat
    case resized(height: Double)

    private enum CodingKeys: String, CodingKey {
        case type, height
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "continueInChat":
            self = .continueInChat
        case "resized":
            self = .resized(height: try container.decode(Double.self, forKey: .height))
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .continueInChat:
            try container.encode("continueInChat", forKey: .type)
        case let .resized(height):
            try container.encode("resized", forKey: .type)
            try container.encode(height, forKey: .height)
        }
    }
}

nonisolated public enum TerminalStripAction: Codable, Hashable, Sendable {
    case select(id: UInt64)
    case close(id: UInt64)
    case new

    private enum CodingKeys: String, CodingKey {
        case type, id
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "select":
            self = .select(id: try container.decode(UInt64.self, forKey: .id))
        case "close":
            self = .close(id: try container.decode(UInt64.self, forKey: .id))
        case "new":
            self = .new
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .select(id):
            try container.encode("select", forKey: .type)
            try container.encode(id, forKey: .id)
        case let .close(id):
            try container.encode("close", forKey: .type)
            try container.encode(id, forKey: .id)
        case .new:
            try container.encode("new", forKey: .type)
        }
    }
}

nonisolated public enum NoticeTone: Codable, Hashable, Sendable {
    case done
    case hint
    case failed

    private enum CodingKeys: String, CodingKey {
        case type
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "done":
            self = .done
        case "hint":
            self = .hint
        case "failed":
            self = .failed
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .done:
            try container.encode("done", forKey: .type)
        case .hint:
            try container.encode("hint", forKey: .type)
        case .failed:
            try container.encode("failed", forKey: .type)
        }
    }
}

nonisolated public enum PaletteAction: Codable, Hashable, Sendable {
    case query(text: String)
    case run(generation: UInt64, row: UInt64?, query: String, shift: Bool, option: Bool, command: Bool)
    case close

    private enum CodingKeys: String, CodingKey {
        case type, command, generation, option, query, row, shift, text
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "query":
            self = .query(text: try container.decode(String.self, forKey: .text))
        case "run":
            self = .run(generation: try container.decode(UInt64.self, forKey: .generation), row: try container.decodeIfPresent(UInt64.self, forKey: .row), query: try container.decode(String.self, forKey: .query), shift: try container.decode(Bool.self, forKey: .shift), option: try container.decode(Bool.self, forKey: .option), command: try container.decode(Bool.self, forKey: .command))
        case "close":
            self = .close
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .query(text):
            try container.encode("query", forKey: .type)
            try container.encode(text, forKey: .text)
        case let .run(generation, row, query, shift, option, command):
            try container.encode("run", forKey: .type)
            try container.encode(generation, forKey: .generation)
            try container.encodeIfPresent(row, forKey: .row)
            try container.encode(query, forKey: .query)
            try container.encode(shift, forKey: .shift)
            try container.encode(option, forKey: .option)
            try container.encode(command, forKey: .command)
        case .close:
            try container.encode("close", forKey: .type)
        }
    }
}

nonisolated public enum SheetItem: Codable, Hashable, Sendable {
    case field(label: String, text: String, placeholder: String, secure: Bool, titled: Bool, autofill: String, multiline: Bool, required: Bool)
    case choice(label: String, options: [String], selected: UInt32, titled: Bool, inline: Bool, enabledFor: SheetCondition?)
    case toggle(title: String, on: Bool)
    case radios(label: String, groups: [SheetRadioGroup], follows: UInt32?, note: String)
    case heading(text: String)
    case text(label: String, text: String)

    private enum CodingKeys: String, CodingKey {
        case type, autofill, enabledFor, follows, groups, inline, label, multiline, note, on, options, placeholder, required, secure, selected, text, title, titled
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "field":
            self = .field(label: try container.decode(String.self, forKey: .label), text: try container.decode(String.self, forKey: .text), placeholder: try container.decode(String.self, forKey: .placeholder), secure: try container.decode(Bool.self, forKey: .secure), titled: try container.decode(Bool.self, forKey: .titled), autofill: try container.decode(String.self, forKey: .autofill), multiline: try container.decode(Bool.self, forKey: .multiline), required: try container.decode(Bool.self, forKey: .required))
        case "choice":
            self = .choice(label: try container.decode(String.self, forKey: .label), options: try container.decode([String].self, forKey: .options), selected: try container.decode(UInt32.self, forKey: .selected), titled: try container.decode(Bool.self, forKey: .titled), inline: try container.decode(Bool.self, forKey: .inline), enabledFor: try container.decodeIfPresent(SheetCondition.self, forKey: .enabledFor))
        case "toggle":
            self = .toggle(title: try container.decode(String.self, forKey: .title), on: try container.decode(Bool.self, forKey: .on))
        case "radios":
            self = .radios(label: try container.decode(String.self, forKey: .label), groups: try container.decode([SheetRadioGroup].self, forKey: .groups), follows: try container.decodeIfPresent(UInt32.self, forKey: .follows), note: try container.decode(String.self, forKey: .note))
        case "heading":
            self = .heading(text: try container.decode(String.self, forKey: .text))
        case "text":
            self = .text(label: try container.decode(String.self, forKey: .label), text: try container.decode(String.self, forKey: .text))
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .field(label, text, placeholder, secure, titled, autofill, multiline, required):
            try container.encode("field", forKey: .type)
            try container.encode(label, forKey: .label)
            try container.encode(text, forKey: .text)
            try container.encode(placeholder, forKey: .placeholder)
            try container.encode(secure, forKey: .secure)
            try container.encode(titled, forKey: .titled)
            try container.encode(autofill, forKey: .autofill)
            try container.encode(multiline, forKey: .multiline)
            try container.encode(required, forKey: .required)
        case let .choice(label, options, selected, titled, inline, enabledFor):
            try container.encode("choice", forKey: .type)
            try container.encode(label, forKey: .label)
            try container.encode(options, forKey: .options)
            try container.encode(selected, forKey: .selected)
            try container.encode(titled, forKey: .titled)
            try container.encode(inline, forKey: .inline)
            try container.encodeIfPresent(enabledFor, forKey: .enabledFor)
        case let .toggle(title, on):
            try container.encode("toggle", forKey: .type)
            try container.encode(title, forKey: .title)
            try container.encode(on, forKey: .on)
        case let .radios(label, groups, follows, note):
            try container.encode("radios", forKey: .type)
            try container.encode(label, forKey: .label)
            try container.encode(groups, forKey: .groups)
            try container.encodeIfPresent(follows, forKey: .follows)
            try container.encode(note, forKey: .note)
        case let .heading(text):
            try container.encode("heading", forKey: .type)
            try container.encode(text, forKey: .text)
        case let .text(label, text):
            try container.encode("text", forKey: .type)
            try container.encode(label, forKey: .label)
            try container.encode(text, forKey: .text)
        }
    }
}

nonisolated public enum Command: Codable, Hashable, Sendable {
    case closeTerminal(terminal: UInt64)
    case reopenClosedTerminal(closed: UInt64)
    case reopenClosedTab(closed: UInt64)
    case reopenClosedWindow(closed: UInt64)
    case runRecipe(recipe: String)
    case editRecipe(recipe: String)
    case deleteRecipe(recipe: String)
    case editQuickPrompt(prompt: String)
    case deleteQuickPrompt(prompt: String)
    case moveQuickPrompt(prompt: String, up: Bool)
    case registerAgentClient(client: String)
    case unregisterAgentClient(client: String)
    case showAgentClientContent(client: String)
    case revealAgentClientConfig(client: String)
    case revokeAgentClient(client: String, space: String)
    case resetSiteZoom(host: String)
    case newTab
    case showRecipeSettings
    case performExtensionAction(id: String)
    case toggleExtensionPinned(id: String)
    case allowExtensionOnSite(id: String, host: String)
    case newSpace(space: String?)
    case switchToSpace(space: String)
    case selectAdjacentSpace(next: Bool)
    case newTabInSpace(space: String?)
    case newFolderInSpace(space: String?)
    case editSpace(space: String?)
    case deleteSpace(space: String?)
    case showWorkingFolder(space: String?)
    case moveSpace(space: String?, up: Bool)
    case toggleAllSpaces(space: String?)
    case editProfile(space: String?)
    case deleteProfile(space: String?)

    private enum CodingKeys: String, CodingKey {
        case type, client, closed, host, id, next, prompt, recipe, space, terminal, up
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "closeTerminal":
            self = .closeTerminal(terminal: try container.decode(UInt64.self, forKey: .terminal))
        case "reopenClosedTerminal":
            self = .reopenClosedTerminal(closed: try container.decode(UInt64.self, forKey: .closed))
        case "reopenClosedTab":
            self = .reopenClosedTab(closed: try container.decode(UInt64.self, forKey: .closed))
        case "reopenClosedWindow":
            self = .reopenClosedWindow(closed: try container.decode(UInt64.self, forKey: .closed))
        case "runRecipe":
            self = .runRecipe(recipe: try container.decode(String.self, forKey: .recipe))
        case "editRecipe":
            self = .editRecipe(recipe: try container.decode(String.self, forKey: .recipe))
        case "deleteRecipe":
            self = .deleteRecipe(recipe: try container.decode(String.self, forKey: .recipe))
        case "editQuickPrompt":
            self = .editQuickPrompt(prompt: try container.decode(String.self, forKey: .prompt))
        case "deleteQuickPrompt":
            self = .deleteQuickPrompt(prompt: try container.decode(String.self, forKey: .prompt))
        case "moveQuickPrompt":
            self = .moveQuickPrompt(prompt: try container.decode(String.self, forKey: .prompt), up: try container.decode(Bool.self, forKey: .up))
        case "registerAgentClient":
            self = .registerAgentClient(client: try container.decode(String.self, forKey: .client))
        case "unregisterAgentClient":
            self = .unregisterAgentClient(client: try container.decode(String.self, forKey: .client))
        case "showAgentClientContent":
            self = .showAgentClientContent(client: try container.decode(String.self, forKey: .client))
        case "revealAgentClientConfig":
            self = .revealAgentClientConfig(client: try container.decode(String.self, forKey: .client))
        case "revokeAgentClient":
            self = .revokeAgentClient(client: try container.decode(String.self, forKey: .client), space: try container.decode(String.self, forKey: .space))
        case "resetSiteZoom":
            self = .resetSiteZoom(host: try container.decode(String.self, forKey: .host))
        case "newTab":
            self = .newTab
        case "showRecipeSettings":
            self = .showRecipeSettings
        case "performExtensionAction":
            self = .performExtensionAction(id: try container.decode(String.self, forKey: .id))
        case "toggleExtensionPinned":
            self = .toggleExtensionPinned(id: try container.decode(String.self, forKey: .id))
        case "allowExtensionOnSite":
            self = .allowExtensionOnSite(id: try container.decode(String.self, forKey: .id), host: try container.decode(String.self, forKey: .host))
        case "newSpace":
            self = .newSpace(space: try container.decodeIfPresent(String.self, forKey: .space))
        case "switchToSpace":
            self = .switchToSpace(space: try container.decode(String.self, forKey: .space))
        case "selectAdjacentSpace":
            self = .selectAdjacentSpace(next: try container.decode(Bool.self, forKey: .next))
        case "newTabInSpace":
            self = .newTabInSpace(space: try container.decodeIfPresent(String.self, forKey: .space))
        case "newFolderInSpace":
            self = .newFolderInSpace(space: try container.decodeIfPresent(String.self, forKey: .space))
        case "editSpace":
            self = .editSpace(space: try container.decodeIfPresent(String.self, forKey: .space))
        case "deleteSpace":
            self = .deleteSpace(space: try container.decodeIfPresent(String.self, forKey: .space))
        case "showWorkingFolder":
            self = .showWorkingFolder(space: try container.decodeIfPresent(String.self, forKey: .space))
        case "moveSpace":
            self = .moveSpace(space: try container.decodeIfPresent(String.self, forKey: .space), up: try container.decode(Bool.self, forKey: .up))
        case "toggleAllSpaces":
            self = .toggleAllSpaces(space: try container.decodeIfPresent(String.self, forKey: .space))
        case "editProfile":
            self = .editProfile(space: try container.decodeIfPresent(String.self, forKey: .space))
        case "deleteProfile":
            self = .deleteProfile(space: try container.decodeIfPresent(String.self, forKey: .space))
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .closeTerminal(terminal):
            try container.encode("closeTerminal", forKey: .type)
            try container.encode(terminal, forKey: .terminal)
        case let .reopenClosedTerminal(closed):
            try container.encode("reopenClosedTerminal", forKey: .type)
            try container.encode(closed, forKey: .closed)
        case let .reopenClosedTab(closed):
            try container.encode("reopenClosedTab", forKey: .type)
            try container.encode(closed, forKey: .closed)
        case let .reopenClosedWindow(closed):
            try container.encode("reopenClosedWindow", forKey: .type)
            try container.encode(closed, forKey: .closed)
        case let .runRecipe(recipe):
            try container.encode("runRecipe", forKey: .type)
            try container.encode(recipe, forKey: .recipe)
        case let .editRecipe(recipe):
            try container.encode("editRecipe", forKey: .type)
            try container.encode(recipe, forKey: .recipe)
        case let .deleteRecipe(recipe):
            try container.encode("deleteRecipe", forKey: .type)
            try container.encode(recipe, forKey: .recipe)
        case let .editQuickPrompt(prompt):
            try container.encode("editQuickPrompt", forKey: .type)
            try container.encode(prompt, forKey: .prompt)
        case let .deleteQuickPrompt(prompt):
            try container.encode("deleteQuickPrompt", forKey: .type)
            try container.encode(prompt, forKey: .prompt)
        case let .moveQuickPrompt(prompt, up):
            try container.encode("moveQuickPrompt", forKey: .type)
            try container.encode(prompt, forKey: .prompt)
            try container.encode(up, forKey: .up)
        case let .registerAgentClient(client):
            try container.encode("registerAgentClient", forKey: .type)
            try container.encode(client, forKey: .client)
        case let .unregisterAgentClient(client):
            try container.encode("unregisterAgentClient", forKey: .type)
            try container.encode(client, forKey: .client)
        case let .showAgentClientContent(client):
            try container.encode("showAgentClientContent", forKey: .type)
            try container.encode(client, forKey: .client)
        case let .revealAgentClientConfig(client):
            try container.encode("revealAgentClientConfig", forKey: .type)
            try container.encode(client, forKey: .client)
        case let .revokeAgentClient(client, space):
            try container.encode("revokeAgentClient", forKey: .type)
            try container.encode(client, forKey: .client)
            try container.encode(space, forKey: .space)
        case let .resetSiteZoom(host):
            try container.encode("resetSiteZoom", forKey: .type)
            try container.encode(host, forKey: .host)
        case .newTab:
            try container.encode("newTab", forKey: .type)
        case .showRecipeSettings:
            try container.encode("showRecipeSettings", forKey: .type)
        case let .performExtensionAction(id):
            try container.encode("performExtensionAction", forKey: .type)
            try container.encode(id, forKey: .id)
        case let .toggleExtensionPinned(id):
            try container.encode("toggleExtensionPinned", forKey: .type)
            try container.encode(id, forKey: .id)
        case let .allowExtensionOnSite(id, host):
            try container.encode("allowExtensionOnSite", forKey: .type)
            try container.encode(id, forKey: .id)
            try container.encode(host, forKey: .host)
        case let .newSpace(space):
            try container.encode("newSpace", forKey: .type)
            try container.encodeIfPresent(space, forKey: .space)
        case let .switchToSpace(space):
            try container.encode("switchToSpace", forKey: .type)
            try container.encode(space, forKey: .space)
        case let .selectAdjacentSpace(next):
            try container.encode("selectAdjacentSpace", forKey: .type)
            try container.encode(next, forKey: .next)
        case let .newTabInSpace(space):
            try container.encode("newTabInSpace", forKey: .type)
            try container.encodeIfPresent(space, forKey: .space)
        case let .newFolderInSpace(space):
            try container.encode("newFolderInSpace", forKey: .type)
            try container.encodeIfPresent(space, forKey: .space)
        case let .editSpace(space):
            try container.encode("editSpace", forKey: .type)
            try container.encodeIfPresent(space, forKey: .space)
        case let .deleteSpace(space):
            try container.encode("deleteSpace", forKey: .type)
            try container.encodeIfPresent(space, forKey: .space)
        case let .showWorkingFolder(space):
            try container.encode("showWorkingFolder", forKey: .type)
            try container.encodeIfPresent(space, forKey: .space)
        case let .moveSpace(space, up):
            try container.encode("moveSpace", forKey: .type)
            try container.encodeIfPresent(space, forKey: .space)
            try container.encode(up, forKey: .up)
        case let .toggleAllSpaces(space):
            try container.encode("toggleAllSpaces", forKey: .type)
            try container.encodeIfPresent(space, forKey: .space)
        case let .editProfile(space):
            try container.encode("editProfile", forKey: .type)
            try container.encodeIfPresent(space, forKey: .space)
        case let .deleteProfile(space):
            try container.encode("deleteProfile", forKey: .type)
            try container.encodeIfPresent(space, forKey: .space)
        }
    }
}

nonisolated public enum SettingsPane: Codable, Hashable, Sendable {
    case general
    case appearance
    case tabs
    case browsing
    case terminal
    case agent
    case privacy
    case extensions
    case sitePermissions

    private enum CodingKeys: String, CodingKey {
        case type
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "general":
            self = .general
        case "appearance":
            self = .appearance
        case "tabs":
            self = .tabs
        case "browsing":
            self = .browsing
        case "terminal":
            self = .terminal
        case "agent":
            self = .agent
        case "privacy":
            self = .privacy
        case "extensions":
            self = .extensions
        case "sitePermissions":
            self = .sitePermissions
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .general:
            try container.encode("general", forKey: .type)
        case .appearance:
            try container.encode("appearance", forKey: .type)
        case .tabs:
            try container.encode("tabs", forKey: .type)
        case .browsing:
            try container.encode("browsing", forKey: .type)
        case .terminal:
            try container.encode("terminal", forKey: .type)
        case .agent:
            try container.encode("agent", forKey: .type)
        case .privacy:
            try container.encode("privacy", forKey: .type)
        case .extensions:
            try container.encode("extensions", forKey: .type)
        case .sitePermissions:
            try container.encode("sitePermissions", forKey: .type)
        }
    }
}

nonisolated public enum TourImportStatus: Codable, Hashable, Sendable {
    case importing
    case done(browser: String, summary: String)
    case failed(message: String, needsPermission: Bool)

    private enum CodingKeys: String, CodingKey {
        case type, browser, message, needsPermission, summary
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "importing":
            self = .importing
        case "done":
            self = .done(browser: try container.decode(String.self, forKey: .browser), summary: try container.decode(String.self, forKey: .summary))
        case "failed":
            self = .failed(message: try container.decode(String.self, forKey: .message), needsPermission: try container.decode(Bool.self, forKey: .needsPermission))
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .importing:
            try container.encode("importing", forKey: .type)
        case let .done(browser, summary):
            try container.encode("done", forKey: .type)
            try container.encode(browser, forKey: .browser)
            try container.encode(summary, forKey: .summary)
        case let .failed(message, needsPermission):
            try container.encode("failed", forKey: .type)
            try container.encode(message, forKey: .message)
            try container.encode(needsPermission, forKey: .needsPermission)
        }
    }
}

nonisolated public enum PermissionKind: Codable, Hashable, Sendable {
    case notifications
    case camera
    case microphone
    case geolocation
    case agentActions
    case popups
    case insecureHttp

    private enum CodingKeys: String, CodingKey {
        case type
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "notifications":
            self = .notifications
        case "camera":
            self = .camera
        case "microphone":
            self = .microphone
        case "geolocation":
            self = .geolocation
        case "agentActions":
            self = .agentActions
        case "popups":
            self = .popups
        case "insecureHttp":
            self = .insecureHttp
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .notifications:
            try container.encode("notifications", forKey: .type)
        case .camera:
            try container.encode("camera", forKey: .type)
        case .microphone:
            try container.encode("microphone", forKey: .type)
        case .geolocation:
            try container.encode("geolocation", forKey: .type)
        case .agentActions:
            try container.encode("agentActions", forKey: .type)
        case .popups:
            try container.encode("popups", forKey: .type)
        case .insecureHttp:
            try container.encode("insecureHttp", forKey: .type)
        }
    }
}

nonisolated public enum PermissionChoice: Codable, Hashable, Sendable {
    case ask
    case allow
    case deny

    private enum CodingKeys: String, CodingKey {
        case type
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "ask":
            self = .ask
        case "allow":
            self = .allow
        case "deny":
            self = .deny
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .ask:
            try container.encode("ask", forKey: .type)
        case .allow:
            try container.encode("allow", forKey: .type)
        case .deny:
            try container.encode("deny", forKey: .type)
        }
    }
}

nonisolated public enum ExtensionSource: Codable, Hashable, Sendable {
    case store
    case file
    case safari

    private enum CodingKeys: String, CodingKey {
        case type
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "store":
            self = .store
        case "file":
            self = .file
        case "safari":
            self = .safari
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .store:
            try container.encode("store", forKey: .type)
        case .file:
            try container.encode("file", forKey: .type)
        case .safari:
            try container.encode("safari", forKey: .type)
        }
    }
}

nonisolated public enum ExtensionProfiles: Codable, Hashable, Sendable {
    case single(enabled: Bool)
    case several(all: Bool, enabled: [String])

    private enum CodingKeys: String, CodingKey {
        case type, all, enabled
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "single":
            self = .single(enabled: try container.decode(Bool.self, forKey: .enabled))
        case "several":
            self = .several(all: try container.decode(Bool.self, forKey: .all), enabled: try container.decode([String].self, forKey: .enabled))
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .single(enabled):
            try container.encode("single", forKey: .type)
            try container.encode(enabled, forKey: .enabled)
        case let .several(all, enabled):
            try container.encode("several", forKey: .type)
            try container.encode(all, forKey: .all)
            try container.encode(enabled, forKey: .enabled)
        }
    }
}

nonisolated public enum SettingsNav: Codable, Hashable, Sendable {
    case column(width: Double)
    case bar(height: Double)

    private enum CodingKeys: String, CodingKey {
        case type, height, width
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "column":
            self = .column(width: try container.decode(Double.self, forKey: .width))
        case "bar":
            self = .bar(height: try container.decode(Double.self, forKey: .height))
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .column(width):
            try container.encode("column", forKey: .type)
            try container.encode(width, forKey: .width)
        case let .bar(height):
            try container.encode("bar", forKey: .type)
            try container.encode(height, forKey: .height)
        }
    }
}

nonisolated public enum ConnectTargetKind: Codable, Hashable, Sendable {
    case space(label: String)
    case createAgents(space: String, profileName: String?)

    private enum CodingKeys: String, CodingKey {
        case type, label, profileName, space
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "space":
            self = .space(label: try container.decode(String.self, forKey: .label))
        case "createAgents":
            self = .createAgents(space: try container.decode(String.self, forKey: .space), profileName: try container.decodeIfPresent(String.self, forKey: .profileName))
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .space(label):
            try container.encode("space", forKey: .type)
            try container.encode(label, forKey: .label)
        case let .createAgents(space, profileName):
            try container.encode("createAgents", forKey: .type)
            try container.encode(space, forKey: .space)
            try container.encodeIfPresent(profileName, forKey: .profileName)
        }
    }
}

nonisolated public enum AgentClientState: Codable, Hashable, Sendable {
    case registered
    case registeredElsewhere
    case notRegistered

    private enum CodingKeys: String, CodingKey {
        case type
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "registered":
            self = .registered
        case "registeredElsewhere":
            self = .registeredElsewhere
        case "notRegistered":
            self = .notRegistered
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .registered:
            try container.encode("registered", forKey: .type)
        case .registeredElsewhere:
            try container.encode("registeredElsewhere", forKey: .type)
        case .notRegistered:
            try container.encode("notRegistered", forKey: .type)
        }
    }
}

nonisolated public enum QuickPromptTarget: Codable, Hashable, Sendable {
    case page
    case pageAndOther
    case spaceTabs
    case none

    private enum CodingKeys: String, CodingKey {
        case type
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "page":
            self = .page
        case "pageAndOther":
            self = .pageAndOther
        case "spaceTabs":
            self = .spaceTabs
        case "none":
            self = .none
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .page:
            try container.encode("page", forKey: .type)
        case .pageAndOther:
            try container.encode("pageAndOther", forKey: .type)
        case .spaceTabs:
            try container.encode("spaceTabs", forKey: .type)
        case .none:
            try container.encode("none", forKey: .type)
        }
    }
}

nonisolated public enum QuickPromptDelivery: Codable, Hashable, Sendable {
    case send
    case insert

    private enum CodingKeys: String, CodingKey {
        case type
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "send":
            self = .send
        case "insert":
            self = .insert
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .send:
            try container.encode("send", forKey: .type)
        case .insert:
            try container.encode("insert", forKey: .type)
        }
    }
}

nonisolated public enum RecipeSchedule: Codable, Hashable, Sendable {
    case none
    case daily(minute: UInt32)
    case weekly(weekdayName: String, minute: UInt32)
    case every(hours: UInt32)

    private enum CodingKeys: String, CodingKey {
        case type, hours, minute, weekdayName
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "none":
            self = .none
        case "daily":
            self = .daily(minute: try container.decode(UInt32.self, forKey: .minute))
        case "weekly":
            self = .weekly(weekdayName: try container.decode(String.self, forKey: .weekdayName), minute: try container.decode(UInt32.self, forKey: .minute))
        case "every":
            self = .every(hours: try container.decode(UInt32.self, forKey: .hours))
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .none:
            try container.encode("none", forKey: .type)
        case let .daily(minute):
            try container.encode("daily", forKey: .type)
            try container.encode(minute, forKey: .minute)
        case let .weekly(weekdayName, minute):
            try container.encode("weekly", forKey: .type)
            try container.encode(weekdayName, forKey: .weekdayName)
            try container.encode(minute, forKey: .minute)
        case let .every(hours):
            try container.encode("every", forKey: .type)
            try container.encode(hours, forKey: .hours)
        }
    }
}

nonisolated public enum TerminalThemeChoice: Codable, Hashable, Sendable {
    case system
    case light
    case dark

    private enum CodingKeys: String, CodingKey {
        case type
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "system":
            self = .system
        case "light":
            self = .light
        case "dark":
            self = .dark
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .system:
            try container.encode("system", forKey: .type)
        case .light:
            try container.encode("light", forKey: .type)
        case .dark:
            try container.encode("dark", forKey: .type)
        }
    }
}

nonisolated public enum TranslationEngineChoice: Codable, Hashable, Sendable {
    case system
    case claudeCode
    case agy

    private enum CodingKeys: String, CodingKey {
        case type
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "system":
            self = .system
        case "claudeCode":
            self = .claudeCode
        case "agy":
            self = .agy
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .system:
            try container.encode("system", forKey: .type)
        case .claudeCode:
            try container.encode("claudeCode", forKey: .type)
        case .agy:
            try container.encode("agy", forKey: .type)
        }
    }
}

nonisolated public enum ThemeChoice: Codable, Hashable, Sendable {
    case system
    case light
    case dark

    private enum CodingKeys: String, CodingKey {
        case type
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "system":
            self = .system
        case "light":
            self = .light
        case "dark":
            self = .dark
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .system:
            try container.encode("system", forKey: .type)
        case .light:
            try container.encode("light", forKey: .type)
        case .dark:
            try container.encode("dark", forKey: .type)
        }
    }
}

nonisolated public enum LibraryKind: Codable, Hashable, Sendable {
    case history
    case bookmarks

    private enum CodingKeys: String, CodingKey {
        case type
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "history":
            self = .history
        case "bookmarks":
            self = .bookmarks
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .history:
            try container.encode("history", forKey: .type)
        case .bookmarks:
            try container.encode("bookmarks", forKey: .type)
        }
    }
}

nonisolated public enum HistoryPeriod: Codable, Hashable, Sendable {
    case today
    case yesterday
    case lastWeek
    case all

    private enum CodingKeys: String, CodingKey {
        case type
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "today":
            self = .today
        case "yesterday":
            self = .yesterday
        case "lastWeek":
            self = .lastWeek
        case "all":
            self = .all
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .today:
            try container.encode("today", forKey: .type)
        case .yesterday:
            try container.encode("yesterday", forKey: .type)
        case .lastWeek:
            try container.encode("lastWeek", forKey: .type)
        case .all:
            try container.encode("all", forKey: .type)
        }
    }
}

nonisolated public enum LibraryAction: Codable, Hashable, Sendable {
    case search(query: String)
    case setPeriod(period: HistoryPeriod)
    case setGroupedBySite(on: Bool)
    case loadMore(loaded: UInt32)
    case open(urls: [String])
    case delete(urls: [String])
    case deleteSite(site: String)
    case deleteSiteOfPage(url: String)
    case rename(url: String)
    case clearHistory
    case saveColumns(columns: String)

    private enum CodingKeys: String, CodingKey {
        case type, columns, loaded, on, period, query, site, url, urls
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "search":
            self = .search(query: try container.decode(String.self, forKey: .query))
        case "setPeriod":
            self = .setPeriod(period: try container.decode(HistoryPeriod.self, forKey: .period))
        case "setGroupedBySite":
            self = .setGroupedBySite(on: try container.decode(Bool.self, forKey: .on))
        case "loadMore":
            self = .loadMore(loaded: try container.decode(UInt32.self, forKey: .loaded))
        case "open":
            self = .open(urls: try container.decode([String].self, forKey: .urls))
        case "delete":
            self = .delete(urls: try container.decode([String].self, forKey: .urls))
        case "deleteSite":
            self = .deleteSite(site: try container.decode(String.self, forKey: .site))
        case "deleteSiteOfPage":
            self = .deleteSiteOfPage(url: try container.decode(String.self, forKey: .url))
        case "rename":
            self = .rename(url: try container.decode(String.self, forKey: .url))
        case "clearHistory":
            self = .clearHistory
        case "saveColumns":
            self = .saveColumns(columns: try container.decode(String.self, forKey: .columns))
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .search(query):
            try container.encode("search", forKey: .type)
            try container.encode(query, forKey: .query)
        case let .setPeriod(period):
            try container.encode("setPeriod", forKey: .type)
            try container.encode(period, forKey: .period)
        case let .setGroupedBySite(on):
            try container.encode("setGroupedBySite", forKey: .type)
            try container.encode(on, forKey: .on)
        case let .loadMore(loaded):
            try container.encode("loadMore", forKey: .type)
            try container.encode(loaded, forKey: .loaded)
        case let .open(urls):
            try container.encode("open", forKey: .type)
            try container.encode(urls, forKey: .urls)
        case let .delete(urls):
            try container.encode("delete", forKey: .type)
            try container.encode(urls, forKey: .urls)
        case let .deleteSite(site):
            try container.encode("deleteSite", forKey: .type)
            try container.encode(site, forKey: .site)
        case let .deleteSiteOfPage(url):
            try container.encode("deleteSiteOfPage", forKey: .type)
            try container.encode(url, forKey: .url)
        case let .rename(url):
            try container.encode("rename", forKey: .type)
            try container.encode(url, forKey: .url)
        case .clearHistory:
            try container.encode("clearHistory", forKey: .type)
        case let .saveColumns(columns):
            try container.encode("saveColumns", forKey: .type)
            try container.encode(columns, forKey: .columns)
        }
    }
}

nonisolated public enum NewTabAction: Codable, Hashable, Sendable {
    case search(text: String)
    case openShortcut(index: UInt32, url: String)
    case addShortcut
    case editShortcut(index: UInt32, url: String)
    case deleteShortcut(index: UInt32, url: String)
    case reopenClosedTab(closed: UInt64)

    private enum CodingKeys: String, CodingKey {
        case type, closed, index, text, url
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "search":
            self = .search(text: try container.decode(String.self, forKey: .text))
        case "openShortcut":
            self = .openShortcut(index: try container.decode(UInt32.self, forKey: .index), url: try container.decode(String.self, forKey: .url))
        case "addShortcut":
            self = .addShortcut
        case "editShortcut":
            self = .editShortcut(index: try container.decode(UInt32.self, forKey: .index), url: try container.decode(String.self, forKey: .url))
        case "deleteShortcut":
            self = .deleteShortcut(index: try container.decode(UInt32.self, forKey: .index), url: try container.decode(String.self, forKey: .url))
        case "reopenClosedTab":
            self = .reopenClosedTab(closed: try container.decode(UInt64.self, forKey: .closed))
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .search(text):
            try container.encode("search", forKey: .type)
            try container.encode(text, forKey: .text)
        case let .openShortcut(index, url):
            try container.encode("openShortcut", forKey: .type)
            try container.encode(index, forKey: .index)
            try container.encode(url, forKey: .url)
        case .addShortcut:
            try container.encode("addShortcut", forKey: .type)
        case let .editShortcut(index, url):
            try container.encode("editShortcut", forKey: .type)
            try container.encode(index, forKey: .index)
            try container.encode(url, forKey: .url)
        case let .deleteShortcut(index, url):
            try container.encode("deleteShortcut", forKey: .type)
            try container.encode(index, forKey: .index)
            try container.encode(url, forKey: .url)
        case let .reopenClosedTab(closed):
            try container.encode("reopenClosedTab", forKey: .type)
            try container.encode(closed, forKey: .closed)
        }
    }
}

nonisolated public enum SidebarRow: Codable, Hashable, Sendable {
    case space(space: String, name: String, initial: String, collapsible: Bool, collapsed: Bool, current: Bool, dot: SidebarDot, mark: SidebarDot, hidden: Bool, gap: Double, profile: String)
    case folder(space: String, folder: String, name: String, collapsed: Bool, hidden: Bool)
    case group(space: String, host: String, name: String, count: UInt32, icon: UInt64, collapsed: Bool, hidden: Bool)
    case tab(id: UInt64, hidden: Bool, split: UInt32, folder: String)
    case newTab(space: String, name: String, hidden: Bool)

    private enum CodingKeys: String, CodingKey {
        case type, collapsed, collapsible, count, current, dot, folder, gap, hidden, host, icon, id, initial, mark, name, profile, space, split
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "space":
            self = .space(space: try container.decode(String.self, forKey: .space), name: try container.decode(String.self, forKey: .name), initial: try container.decode(String.self, forKey: .initial), collapsible: try container.decode(Bool.self, forKey: .collapsible), collapsed: try container.decode(Bool.self, forKey: .collapsed), current: try container.decode(Bool.self, forKey: .current), dot: try container.decode(SidebarDot.self, forKey: .dot), mark: try container.decode(SidebarDot.self, forKey: .mark), hidden: try container.decode(Bool.self, forKey: .hidden), gap: try container.decode(Double.self, forKey: .gap), profile: try container.decode(String.self, forKey: .profile))
        case "folder":
            self = .folder(space: try container.decode(String.self, forKey: .space), folder: try container.decode(String.self, forKey: .folder), name: try container.decode(String.self, forKey: .name), collapsed: try container.decode(Bool.self, forKey: .collapsed), hidden: try container.decode(Bool.self, forKey: .hidden))
        case "group":
            self = .group(space: try container.decode(String.self, forKey: .space), host: try container.decode(String.self, forKey: .host), name: try container.decode(String.self, forKey: .name), count: try container.decode(UInt32.self, forKey: .count), icon: try container.decode(UInt64.self, forKey: .icon), collapsed: try container.decode(Bool.self, forKey: .collapsed), hidden: try container.decode(Bool.self, forKey: .hidden))
        case "tab":
            self = .tab(id: try container.decode(UInt64.self, forKey: .id), hidden: try container.decode(Bool.self, forKey: .hidden), split: try container.decode(UInt32.self, forKey: .split), folder: try container.decode(String.self, forKey: .folder))
        case "newTab":
            self = .newTab(space: try container.decode(String.self, forKey: .space), name: try container.decode(String.self, forKey: .name), hidden: try container.decode(Bool.self, forKey: .hidden))
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .space(space, name, initial, collapsible, collapsed, current, dot, mark, hidden, gap, profile):
            try container.encode("space", forKey: .type)
            try container.encode(space, forKey: .space)
            try container.encode(name, forKey: .name)
            try container.encode(initial, forKey: .initial)
            try container.encode(collapsible, forKey: .collapsible)
            try container.encode(collapsed, forKey: .collapsed)
            try container.encode(current, forKey: .current)
            try container.encode(dot, forKey: .dot)
            try container.encode(mark, forKey: .mark)
            try container.encode(hidden, forKey: .hidden)
            try container.encode(gap, forKey: .gap)
            try container.encode(profile, forKey: .profile)
        case let .folder(space, folder, name, collapsed, hidden):
            try container.encode("folder", forKey: .type)
            try container.encode(space, forKey: .space)
            try container.encode(folder, forKey: .folder)
            try container.encode(name, forKey: .name)
            try container.encode(collapsed, forKey: .collapsed)
            try container.encode(hidden, forKey: .hidden)
        case let .group(space, host, name, count, icon, collapsed, hidden):
            try container.encode("group", forKey: .type)
            try container.encode(space, forKey: .space)
            try container.encode(host, forKey: .host)
            try container.encode(name, forKey: .name)
            try container.encode(count, forKey: .count)
            try container.encode(icon, forKey: .icon)
            try container.encode(collapsed, forKey: .collapsed)
            try container.encode(hidden, forKey: .hidden)
        case let .tab(id, hidden, split, folder):
            try container.encode("tab", forKey: .type)
            try container.encode(id, forKey: .id)
            try container.encode(hidden, forKey: .hidden)
            try container.encode(split, forKey: .split)
            try container.encode(folder, forKey: .folder)
        case let .newTab(space, name, hidden):
            try container.encode("newTab", forKey: .type)
            try container.encode(space, forKey: .space)
            try container.encode(name, forKey: .name)
            try container.encode(hidden, forKey: .hidden)
        }
    }
}

nonisolated public enum SidebarUpdate: Codable, Hashable, Sendable {
    case full(snapshot: SidebarSnapshot)
    case tabs(change: SidebarTabsChange)
    case slideBegin(previous: SidebarSnapshot?, next: SidebarSnapshot?, width: Double, previousTop: Double, nextTop: Double)
    case slideMove(offset: Double)
    case slideSettle(from: Double, to: Double, old: SidebarSnapshot?, top: Double, duration: Double)
    case slideShort(old: SidebarSnapshot, top: Double, sign: Double, distance: Double, duration: Double)
    case slideEnd
    case revealSpace(space: String)
    case editFolderName(space: String, folder: String)

    private enum CodingKeys: String, CodingKey {
        case type, change, distance, duration, folder, from, next, nextTop, offset, old, previous, previousTop, sign, snapshot, space, to, top, width
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "full":
            self = .full(snapshot: try container.decode(SidebarSnapshot.self, forKey: .snapshot))
        case "tabs":
            self = .tabs(change: try container.decode(SidebarTabsChange.self, forKey: .change))
        case "slideBegin":
            self = .slideBegin(previous: try container.decodeIfPresent(SidebarSnapshot.self, forKey: .previous), next: try container.decodeIfPresent(SidebarSnapshot.self, forKey: .next), width: try container.decode(Double.self, forKey: .width), previousTop: try container.decode(Double.self, forKey: .previousTop), nextTop: try container.decode(Double.self, forKey: .nextTop))
        case "slideMove":
            self = .slideMove(offset: try container.decode(Double.self, forKey: .offset))
        case "slideSettle":
            self = .slideSettle(from: try container.decode(Double.self, forKey: .from), to: try container.decode(Double.self, forKey: .to), old: try container.decodeIfPresent(SidebarSnapshot.self, forKey: .old), top: try container.decode(Double.self, forKey: .top), duration: try container.decode(Double.self, forKey: .duration))
        case "slideShort":
            self = .slideShort(old: try container.decode(SidebarSnapshot.self, forKey: .old), top: try container.decode(Double.self, forKey: .top), sign: try container.decode(Double.self, forKey: .sign), distance: try container.decode(Double.self, forKey: .distance), duration: try container.decode(Double.self, forKey: .duration))
        case "slideEnd":
            self = .slideEnd
        case "revealSpace":
            self = .revealSpace(space: try container.decode(String.self, forKey: .space))
        case "editFolderName":
            self = .editFolderName(space: try container.decode(String.self, forKey: .space), folder: try container.decode(String.self, forKey: .folder))
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .full(snapshot):
            try container.encode("full", forKey: .type)
            try container.encode(snapshot, forKey: .snapshot)
        case let .tabs(change):
            try container.encode("tabs", forKey: .type)
            try container.encode(change, forKey: .change)
        case let .slideBegin(previous, next, width, previousTop, nextTop):
            try container.encode("slideBegin", forKey: .type)
            try container.encodeIfPresent(previous, forKey: .previous)
            try container.encodeIfPresent(next, forKey: .next)
            try container.encode(width, forKey: .width)
            try container.encode(previousTop, forKey: .previousTop)
            try container.encode(nextTop, forKey: .nextTop)
        case let .slideMove(offset):
            try container.encode("slideMove", forKey: .type)
            try container.encode(offset, forKey: .offset)
        case let .slideSettle(from, to, old, top, duration):
            try container.encode("slideSettle", forKey: .type)
            try container.encode(from, forKey: .from)
            try container.encode(to, forKey: .to)
            try container.encodeIfPresent(old, forKey: .old)
            try container.encode(top, forKey: .top)
            try container.encode(duration, forKey: .duration)
        case let .slideShort(old, top, sign, distance, duration):
            try container.encode("slideShort", forKey: .type)
            try container.encode(old, forKey: .old)
            try container.encode(top, forKey: .top)
            try container.encode(sign, forKey: .sign)
            try container.encode(distance, forKey: .distance)
            try container.encode(duration, forKey: .duration)
        case .slideEnd:
            try container.encode("slideEnd", forKey: .type)
        case let .revealSpace(space):
            try container.encode("revealSpace", forKey: .type)
            try container.encode(space, forKey: .space)
        case let .editFolderName(space, folder):
            try container.encode("editFolderName", forKey: .type)
            try container.encode(space, forKey: .space)
            try container.encode(folder, forKey: .folder)
        }
    }
}

nonisolated public enum SidebarDot: Codable, Hashable, Sendable {
    case none
    case busy
    case attention
    case unread

    private enum CodingKeys: String, CodingKey {
        case type
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "none":
            self = .none
        case "busy":
            self = .busy
        case "attention":
            self = .attention
        case "unread":
            self = .unread
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .none:
            try container.encode("none", forKey: .type)
        case .busy:
            try container.encode("busy", forKey: .type)
        case .attention:
            try container.encode("attention", forKey: .type)
        case .unread:
            try container.encode("unread", forKey: .type)
        }
    }
}

nonisolated public enum SidebarTarget: Codable, Hashable, Sendable {
    case tab(id: UInt64)
    case space(space: String)
    case folder(space: String, folder: String)
    case group(space: String, host: String)
    case newTab(space: String)
    case list

    private enum CodingKeys: String, CodingKey {
        case type, folder, host, id, space
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "tab":
            self = .tab(id: try container.decode(UInt64.self, forKey: .id))
        case "space":
            self = .space(space: try container.decode(String.self, forKey: .space))
        case "folder":
            self = .folder(space: try container.decode(String.self, forKey: .space), folder: try container.decode(String.self, forKey: .folder))
        case "group":
            self = .group(space: try container.decode(String.self, forKey: .space), host: try container.decode(String.self, forKey: .host))
        case "newTab":
            self = .newTab(space: try container.decode(String.self, forKey: .space))
        case "list":
            self = .list
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .tab(id):
            try container.encode("tab", forKey: .type)
            try container.encode(id, forKey: .id)
        case let .space(space):
            try container.encode("space", forKey: .type)
            try container.encode(space, forKey: .space)
        case let .folder(space, folder):
            try container.encode("folder", forKey: .type)
            try container.encode(space, forKey: .space)
            try container.encode(folder, forKey: .folder)
        case let .group(space, host):
            try container.encode("group", forKey: .type)
            try container.encode(space, forKey: .space)
            try container.encode(host, forKey: .host)
        case let .newTab(space):
            try container.encode("newTab", forKey: .type)
            try container.encode(space, forKey: .space)
        case .list:
            try container.encode("list", forKey: .type)
        }
    }
}

nonisolated public enum SidebarAction: Codable, Hashable, Sendable {
    case selectTab(id: UInt64)
    case closeTab(id: UInt64)
    case unpinTab(id: UInt64)
    case toggleMute(id: UInt64)
    case toggleSpace(space: String)
    case toggleFolder(space: String, folder: String)
    case toggleGroup(space: String, host: String)
    case newTab(space: String)
    case menu(target: SidebarTarget, x: Double, y: Double)
    case moveTab(id: UInt64, target: SidebarDrop)
    case dragTabOutside(id: UInt64, x: Double, y: Double)
    case dropTab(id: UInt64, onto: TabDrop)
    case moveSpace(space: String, position: UInt32, order: [String])
    case beginTabDrag(id: UInt64, previous: UInt64)
    case cancelTabDrag(id: UInt64)
    case revertTabDrag(id: UInt64)
    case renameFolder(space: String, folder: String, name: String)

    private enum CodingKeys: String, CodingKey {
        case type, folder, host, id, name, onto, order, position, previous, space, target, x, y
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "selectTab":
            self = .selectTab(id: try container.decode(UInt64.self, forKey: .id))
        case "closeTab":
            self = .closeTab(id: try container.decode(UInt64.self, forKey: .id))
        case "unpinTab":
            self = .unpinTab(id: try container.decode(UInt64.self, forKey: .id))
        case "toggleMute":
            self = .toggleMute(id: try container.decode(UInt64.self, forKey: .id))
        case "toggleSpace":
            self = .toggleSpace(space: try container.decode(String.self, forKey: .space))
        case "toggleFolder":
            self = .toggleFolder(space: try container.decode(String.self, forKey: .space), folder: try container.decode(String.self, forKey: .folder))
        case "toggleGroup":
            self = .toggleGroup(space: try container.decode(String.self, forKey: .space), host: try container.decode(String.self, forKey: .host))
        case "newTab":
            self = .newTab(space: try container.decode(String.self, forKey: .space))
        case "menu":
            self = .menu(target: try container.decode(SidebarTarget.self, forKey: .target), x: try container.decode(Double.self, forKey: .x), y: try container.decode(Double.self, forKey: .y))
        case "moveTab":
            self = .moveTab(id: try container.decode(UInt64.self, forKey: .id), target: try container.decode(SidebarDrop.self, forKey: .target))
        case "dragTabOutside":
            self = .dragTabOutside(id: try container.decode(UInt64.self, forKey: .id), x: try container.decode(Double.self, forKey: .x), y: try container.decode(Double.self, forKey: .y))
        case "dropTab":
            self = .dropTab(id: try container.decode(UInt64.self, forKey: .id), onto: try container.decode(TabDrop.self, forKey: .onto))
        case "moveSpace":
            self = .moveSpace(space: try container.decode(String.self, forKey: .space), position: try container.decode(UInt32.self, forKey: .position), order: try container.decode([String].self, forKey: .order))
        case "beginTabDrag":
            self = .beginTabDrag(id: try container.decode(UInt64.self, forKey: .id), previous: try container.decode(UInt64.self, forKey: .previous))
        case "cancelTabDrag":
            self = .cancelTabDrag(id: try container.decode(UInt64.self, forKey: .id))
        case "revertTabDrag":
            self = .revertTabDrag(id: try container.decode(UInt64.self, forKey: .id))
        case "renameFolder":
            self = .renameFolder(space: try container.decode(String.self, forKey: .space), folder: try container.decode(String.self, forKey: .folder), name: try container.decode(String.self, forKey: .name))
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .selectTab(id):
            try container.encode("selectTab", forKey: .type)
            try container.encode(id, forKey: .id)
        case let .closeTab(id):
            try container.encode("closeTab", forKey: .type)
            try container.encode(id, forKey: .id)
        case let .unpinTab(id):
            try container.encode("unpinTab", forKey: .type)
            try container.encode(id, forKey: .id)
        case let .toggleMute(id):
            try container.encode("toggleMute", forKey: .type)
            try container.encode(id, forKey: .id)
        case let .toggleSpace(space):
            try container.encode("toggleSpace", forKey: .type)
            try container.encode(space, forKey: .space)
        case let .toggleFolder(space, folder):
            try container.encode("toggleFolder", forKey: .type)
            try container.encode(space, forKey: .space)
            try container.encode(folder, forKey: .folder)
        case let .toggleGroup(space, host):
            try container.encode("toggleGroup", forKey: .type)
            try container.encode(space, forKey: .space)
            try container.encode(host, forKey: .host)
        case let .newTab(space):
            try container.encode("newTab", forKey: .type)
            try container.encode(space, forKey: .space)
        case let .menu(target, x, y):
            try container.encode("menu", forKey: .type)
            try container.encode(target, forKey: .target)
            try container.encode(x, forKey: .x)
            try container.encode(y, forKey: .y)
        case let .moveTab(id, target):
            try container.encode("moveTab", forKey: .type)
            try container.encode(id, forKey: .id)
            try container.encode(target, forKey: .target)
        case let .dragTabOutside(id, x, y):
            try container.encode("dragTabOutside", forKey: .type)
            try container.encode(id, forKey: .id)
            try container.encode(x, forKey: .x)
            try container.encode(y, forKey: .y)
        case let .dropTab(id, onto):
            try container.encode("dropTab", forKey: .type)
            try container.encode(id, forKey: .id)
            try container.encode(onto, forKey: .onto)
        case let .moveSpace(space, position, order):
            try container.encode("moveSpace", forKey: .type)
            try container.encode(space, forKey: .space)
            try container.encode(position, forKey: .position)
            try container.encode(order, forKey: .order)
        case let .beginTabDrag(id, previous):
            try container.encode("beginTabDrag", forKey: .type)
            try container.encode(id, forKey: .id)
            try container.encode(previous, forKey: .previous)
        case let .cancelTabDrag(id):
            try container.encode("cancelTabDrag", forKey: .type)
            try container.encode(id, forKey: .id)
        case let .revertTabDrag(id):
            try container.encode("revertTabDrag", forKey: .type)
            try container.encode(id, forKey: .id)
        case let .renameFolder(space, folder, name):
            try container.encode("renameFolder", forKey: .type)
            try container.encode(space, forKey: .space)
            try container.encode(folder, forKey: .folder)
            try container.encode(name, forKey: .name)
        }
    }
}

nonisolated public enum TabDrop: Codable, Hashable, Sendable {
    case inPlace
    case splitView(tab: UInt64)
    case folder(tab: UInt64)
    case outside(x: Double, y: Double)

    private enum CodingKeys: String, CodingKey {
        case type, tab, x, y
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "inPlace":
            self = .inPlace
        case "splitView":
            self = .splitView(tab: try container.decode(UInt64.self, forKey: .tab))
        case "folder":
            self = .folder(tab: try container.decode(UInt64.self, forKey: .tab))
        case "outside":
            self = .outside(x: try container.decode(Double.self, forKey: .x), y: try container.decode(Double.self, forKey: .y))
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .inPlace:
            try container.encode("inPlace", forKey: .type)
        case let .splitView(tab):
            try container.encode("splitView", forKey: .type)
            try container.encode(tab, forKey: .tab)
        case let .folder(tab):
            try container.encode("folder", forKey: .type)
            try container.encode(tab, forKey: .tab)
        case let .outside(x, y):
            try container.encode("outside", forKey: .type)
            try container.encode(x, forKey: .x)
            try container.encode(y, forKey: .y)
        }
    }
}

nonisolated public enum SidebarDrop: Codable, Hashable, Sendable {
    case row(id: UInt64)
    case folder(folder: String)
    case end

    private enum CodingKeys: String, CodingKey {
        case type, folder, id
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "row":
            self = .row(id: try container.decode(UInt64.self, forKey: .id))
        case "folder":
            self = .folder(folder: try container.decode(String.self, forKey: .folder))
        case "end":
            self = .end
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .row(id):
            try container.encode("row", forKey: .type)
            try container.encode(id, forKey: .id)
        case let .folder(folder):
            try container.encode("folder", forKey: .type)
            try container.encode(folder, forKey: .folder)
        case .end:
            try container.encode("end", forKey: .type)
        }
    }
}

nonisolated public enum StripTarget: Codable, Hashable, Sendable {
    case dot(key: String, profile: Bool)
    case profile
    case empty

    private enum CodingKeys: String, CodingKey {
        case type, key, profile
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "dot":
            self = .dot(key: try container.decode(String.self, forKey: .key), profile: try container.decode(Bool.self, forKey: .profile))
        case "profile":
            self = .profile
        case "empty":
            self = .empty
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .dot(key, profile):
            try container.encode("dot", forKey: .type)
            try container.encode(key, forKey: .key)
            try container.encode(profile, forKey: .profile)
        case .profile:
            try container.encode("profile", forKey: .type)
        case .empty:
            try container.encode("empty", forKey: .type)
        }
    }
}

nonisolated public enum SpaceStripAction: Codable, Hashable, Sendable {
    case press(key: String, profile: Bool)
    case menu(target: StripTarget, x: Double, y: Double)
    case newSpace
    case moveSpace(space: String, position: UInt32, order: [String])

    private enum CodingKeys: String, CodingKey {
        case type, key, order, position, profile, space, target, x, y
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "press":
            self = .press(key: try container.decode(String.self, forKey: .key), profile: try container.decode(Bool.self, forKey: .profile))
        case "menu":
            self = .menu(target: try container.decode(StripTarget.self, forKey: .target), x: try container.decode(Double.self, forKey: .x), y: try container.decode(Double.self, forKey: .y))
        case "newSpace":
            self = .newSpace
        case "moveSpace":
            self = .moveSpace(space: try container.decode(String.self, forKey: .space), position: try container.decode(UInt32.self, forKey: .position), order: try container.decode([String].self, forKey: .order))
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .press(key, profile):
            try container.encode("press", forKey: .type)
            try container.encode(key, forKey: .key)
            try container.encode(profile, forKey: .profile)
        case let .menu(target, x, y):
            try container.encode("menu", forKey: .type)
            try container.encode(target, forKey: .target)
            try container.encode(x, forKey: .x)
            try container.encode(y, forKey: .y)
        case .newSpace:
            try container.encode("newSpace", forKey: .type)
        case let .moveSpace(space, position, order):
            try container.encode("moveSpace", forKey: .type)
            try container.encode(space, forKey: .space)
            try container.encode(position, forKey: .position)
            try container.encode(order, forKey: .order)
        }
    }
}

nonisolated public enum AddressTint: Codable, Hashable, Sendable {
    case secondary
    case text
    case accent
    case yellow
    case warning

    private enum CodingKeys: String, CodingKey {
        case type
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "secondary":
            self = .secondary
        case "text":
            self = .text
        case "accent":
            self = .accent
        case "yellow":
            self = .yellow
        case "warning":
            self = .warning
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .secondary:
            try container.encode("secondary", forKey: .type)
        case .text:
            try container.encode("text", forKey: .type)
        case .accent:
            try container.encode("accent", forKey: .type)
        case .yellow:
            try container.encode("yellow", forKey: .type)
        case .warning:
            try container.encode("warning", forKey: .type)
        }
    }
}

nonisolated public enum PrivateNewTabAction: Codable, Hashable, Sendable {
    case press
    case menu(x: Double, y: Double)

    private enum CodingKeys: String, CodingKey {
        case type, x, y
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "press":
            self = .press
        case "menu":
            self = .menu(x: try container.decode(Double.self, forKey: .x), y: try container.decode(Double.self, forKey: .y))
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .press:
            try container.encode("press", forKey: .type)
        case let .menu(x, y):
            try container.encode("menu", forKey: .type)
            try container.encode(x, forKey: .x)
            try container.encode(y, forKey: .y)
        }
    }
}

nonisolated public enum ToolbarAction: Codable, Hashable, Sendable {
    case press(id: String, x: Double, width: Double)

    private enum CodingKeys: String, CodingKey {
        case type, id, width, x
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "press":
            self = .press(id: try container.decode(String.self, forKey: .id), x: try container.decode(Double.self, forKey: .x), width: try container.decode(Double.self, forKey: .width))
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .press(id, x, width):
            try container.encode("press", forKey: .type)
            try container.encode(id, forKey: .id)
            try container.encode(x, forKey: .x)
            try container.encode(width, forKey: .width)
        }
    }
}

nonisolated public enum ResponsiveAction: Codable, Hashable, Sendable {
    case device(index: UInt32)
    case size(width: String, height: String)
    case rotate
    case scale(index: UInt32)
    case mobile
    case done

    private enum CodingKeys: String, CodingKey {
        case type, height, index, width
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "device":
            self = .device(index: try container.decode(UInt32.self, forKey: .index))
        case "size":
            self = .size(width: try container.decode(String.self, forKey: .width), height: try container.decode(String.self, forKey: .height))
        case "rotate":
            self = .rotate
        case "scale":
            self = .scale(index: try container.decode(UInt32.self, forKey: .index))
        case "mobile":
            self = .mobile
        case "done":
            self = .done
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .device(index):
            try container.encode("device", forKey: .type)
            try container.encode(index, forKey: .index)
        case let .size(width, height):
            try container.encode("size", forKey: .type)
            try container.encode(width, forKey: .width)
            try container.encode(height, forKey: .height)
        case .rotate:
            try container.encode("rotate", forKey: .type)
        case let .scale(index):
            try container.encode("scale", forKey: .type)
            try container.encode(index, forKey: .index)
        case .mobile:
            try container.encode("mobile", forKey: .type)
        case .done:
            try container.encode("done", forKey: .type)
        }
    }
}

nonisolated public enum Action: Codable, Hashable, Sendable {
    case selectSettingsPane(pane: SettingsPane)
    case closeSettings
    case setTheme(theme: ThemeChoice)
    case setTabSleep(minutes: UInt64)
    case setSiteStacks(on: Bool)
    case clearNeverStacked
    case setNewTabOpensAgent(on: Bool)
    case setSearchEngine(key: String)
    case setSearchSuggestions(on: Bool)
    case chooseDownloadFolder
    case setAskWhereToSave(on: Bool)
    case setTranslationEngine(engine: TranslationEngineChoice)
    case setTranslationModel(id: String)
    case setDefaultZoom(zoom: Double)
    case setAutoPictureInPicture(on: Bool)
    case setTerminalEnabled(on: Bool)
    case setTerminalTheme(theme: TerminalThemeChoice)
    case setTerminalThemeName(name: String)
    case setTerminalFont(family: String)
    case setTerminalFontSize(points: UInt32)
    case setTerminalScrollback(megabytes: UInt32)
    case setTerminalOptionAsMeta(on: Bool)
    case setTerminalNotify(on: Bool)
    case setTerminalRestoreContent(on: Bool)
    case setTerminalPreventSleep(on: Bool)
    case setContentBlocking(on: Bool)
    case setCookieConsent(on: Bool)
    case setHttpsOnly(on: Bool)
    case blockSiteAgain(profile: String, domain: String)
    case updateFilterLists
    case clearBrowsingData
    case setAgentConfirmsRiskyOnly(on: Bool)
    case setAgentConnections(on: Bool)
    case setAgentDefaultSpace(space: String)
    case addQuickPrompt
    case addRecipe
    case tourContinue
    case tourBack
    case tourEnd
    case tourImport(source: UInt32, profile: UInt32)
    case tourOpenFullDiskAccess
    case tourRegisterClient(client: String)
    case setPermissionDefault(permission: PermissionKind, deny: Bool)
    case showPermissionsOfSpace(space: String)
    case setSitePermission(space: String, origin: String, permission: PermissionKind, choice: PermissionChoice)
    case forgetSitePermissions(space: String, origin: String)
    case addExtensionFromStore
    case addExtensionFromFile
    case addSafariExtension(path: String)
    case removeExtension(id: String)
    case reviewExtensionUpdate(id: String)
    case setExtensionEnabled(id: String, on: Bool)
    case chooseExtensionProfiles(id: String)
    case setExtensionPrivate(id: String, on: Bool)
    case setExtensionPinned(id: String, on: Bool)
    case setExtensionSiteAccess(id: String, limited: Bool)
    case removeExtensionSite(id: String, host: String)
    case openExtensionOptions(id: String)
    case makeDefaultBrowser
    case setLanguage(code: String?)
    case restart
    case setCloseWindowShortcut(on: Bool)
    case showTour
    case library(action: LibraryAction)
    case newTab(action: NewTabAction)
    case findBar(action: FindBarAction)
    case downloads(action: DownloadsAction)
    case chat(action: ChatAction)
    case approval(action: ApprovalAction)
    case peek(action: PeekAction)
    case explain(action: ExplainAction)
    case terminalStrip(action: TerminalStripAction)
    case palette(action: PaletteAction)
    case sidebar(action: SidebarAction)
    case run(command: Command)
    case answer(request: UInt64, choice: UInt32, values: [String])
    case sheetChanged(request: UInt64, values: [String], edited: UInt32)
    case ping(sequence: UInt64)
    case spaceStrip(action: SpaceStripAction)
    case toolbar(action: ToolbarAction)
    case openSuggestion(index: UInt32)
    case privateNewTab(action: PrivateNewTabAction)
    case responsive(tab: UInt64, action: ResponsiveAction)

    private enum CodingKeys: String, CodingKey {
        case type, action, choice, client, code, command, deny, domain, edited, engine, family, host, id, index, key, limited, megabytes, minutes, name, on, origin, pane, path, permission, points, profile, request, sequence, source, space, tab, theme, values, zoom
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "selectSettingsPane":
            self = .selectSettingsPane(pane: try container.decode(SettingsPane.self, forKey: .pane))
        case "closeSettings":
            self = .closeSettings
        case "setTheme":
            self = .setTheme(theme: try container.decode(ThemeChoice.self, forKey: .theme))
        case "setTabSleep":
            self = .setTabSleep(minutes: try container.decode(UInt64.self, forKey: .minutes))
        case "setSiteStacks":
            self = .setSiteStacks(on: try container.decode(Bool.self, forKey: .on))
        case "clearNeverStacked":
            self = .clearNeverStacked
        case "setNewTabOpensAgent":
            self = .setNewTabOpensAgent(on: try container.decode(Bool.self, forKey: .on))
        case "setSearchEngine":
            self = .setSearchEngine(key: try container.decode(String.self, forKey: .key))
        case "setSearchSuggestions":
            self = .setSearchSuggestions(on: try container.decode(Bool.self, forKey: .on))
        case "chooseDownloadFolder":
            self = .chooseDownloadFolder
        case "setAskWhereToSave":
            self = .setAskWhereToSave(on: try container.decode(Bool.self, forKey: .on))
        case "setTranslationEngine":
            self = .setTranslationEngine(engine: try container.decode(TranslationEngineChoice.self, forKey: .engine))
        case "setTranslationModel":
            self = .setTranslationModel(id: try container.decode(String.self, forKey: .id))
        case "setDefaultZoom":
            self = .setDefaultZoom(zoom: try container.decode(Double.self, forKey: .zoom))
        case "setAutoPictureInPicture":
            self = .setAutoPictureInPicture(on: try container.decode(Bool.self, forKey: .on))
        case "setTerminalEnabled":
            self = .setTerminalEnabled(on: try container.decode(Bool.self, forKey: .on))
        case "setTerminalTheme":
            self = .setTerminalTheme(theme: try container.decode(TerminalThemeChoice.self, forKey: .theme))
        case "setTerminalThemeName":
            self = .setTerminalThemeName(name: try container.decode(String.self, forKey: .name))
        case "setTerminalFont":
            self = .setTerminalFont(family: try container.decode(String.self, forKey: .family))
        case "setTerminalFontSize":
            self = .setTerminalFontSize(points: try container.decode(UInt32.self, forKey: .points))
        case "setTerminalScrollback":
            self = .setTerminalScrollback(megabytes: try container.decode(UInt32.self, forKey: .megabytes))
        case "setTerminalOptionAsMeta":
            self = .setTerminalOptionAsMeta(on: try container.decode(Bool.self, forKey: .on))
        case "setTerminalNotify":
            self = .setTerminalNotify(on: try container.decode(Bool.self, forKey: .on))
        case "setTerminalRestoreContent":
            self = .setTerminalRestoreContent(on: try container.decode(Bool.self, forKey: .on))
        case "setTerminalPreventSleep":
            self = .setTerminalPreventSleep(on: try container.decode(Bool.self, forKey: .on))
        case "setContentBlocking":
            self = .setContentBlocking(on: try container.decode(Bool.self, forKey: .on))
        case "setCookieConsent":
            self = .setCookieConsent(on: try container.decode(Bool.self, forKey: .on))
        case "setHttpsOnly":
            self = .setHttpsOnly(on: try container.decode(Bool.self, forKey: .on))
        case "blockSiteAgain":
            self = .blockSiteAgain(profile: try container.decode(String.self, forKey: .profile), domain: try container.decode(String.self, forKey: .domain))
        case "updateFilterLists":
            self = .updateFilterLists
        case "clearBrowsingData":
            self = .clearBrowsingData
        case "setAgentConfirmsRiskyOnly":
            self = .setAgentConfirmsRiskyOnly(on: try container.decode(Bool.self, forKey: .on))
        case "setAgentConnections":
            self = .setAgentConnections(on: try container.decode(Bool.self, forKey: .on))
        case "setAgentDefaultSpace":
            self = .setAgentDefaultSpace(space: try container.decode(String.self, forKey: .space))
        case "addQuickPrompt":
            self = .addQuickPrompt
        case "addRecipe":
            self = .addRecipe
        case "tourContinue":
            self = .tourContinue
        case "tourBack":
            self = .tourBack
        case "tourEnd":
            self = .tourEnd
        case "tourImport":
            self = .tourImport(source: try container.decode(UInt32.self, forKey: .source), profile: try container.decode(UInt32.self, forKey: .profile))
        case "tourOpenFullDiskAccess":
            self = .tourOpenFullDiskAccess
        case "tourRegisterClient":
            self = .tourRegisterClient(client: try container.decode(String.self, forKey: .client))
        case "setPermissionDefault":
            self = .setPermissionDefault(permission: try container.decode(PermissionKind.self, forKey: .permission), deny: try container.decode(Bool.self, forKey: .deny))
        case "showPermissionsOfSpace":
            self = .showPermissionsOfSpace(space: try container.decode(String.self, forKey: .space))
        case "setSitePermission":
            self = .setSitePermission(space: try container.decode(String.self, forKey: .space), origin: try container.decode(String.self, forKey: .origin), permission: try container.decode(PermissionKind.self, forKey: .permission), choice: try container.decode(PermissionChoice.self, forKey: .choice))
        case "forgetSitePermissions":
            self = .forgetSitePermissions(space: try container.decode(String.self, forKey: .space), origin: try container.decode(String.self, forKey: .origin))
        case "addExtensionFromStore":
            self = .addExtensionFromStore
        case "addExtensionFromFile":
            self = .addExtensionFromFile
        case "addSafariExtension":
            self = .addSafariExtension(path: try container.decode(String.self, forKey: .path))
        case "removeExtension":
            self = .removeExtension(id: try container.decode(String.self, forKey: .id))
        case "reviewExtensionUpdate":
            self = .reviewExtensionUpdate(id: try container.decode(String.self, forKey: .id))
        case "setExtensionEnabled":
            self = .setExtensionEnabled(id: try container.decode(String.self, forKey: .id), on: try container.decode(Bool.self, forKey: .on))
        case "chooseExtensionProfiles":
            self = .chooseExtensionProfiles(id: try container.decode(String.self, forKey: .id))
        case "setExtensionPrivate":
            self = .setExtensionPrivate(id: try container.decode(String.self, forKey: .id), on: try container.decode(Bool.self, forKey: .on))
        case "setExtensionPinned":
            self = .setExtensionPinned(id: try container.decode(String.self, forKey: .id), on: try container.decode(Bool.self, forKey: .on))
        case "setExtensionSiteAccess":
            self = .setExtensionSiteAccess(id: try container.decode(String.self, forKey: .id), limited: try container.decode(Bool.self, forKey: .limited))
        case "removeExtensionSite":
            self = .removeExtensionSite(id: try container.decode(String.self, forKey: .id), host: try container.decode(String.self, forKey: .host))
        case "openExtensionOptions":
            self = .openExtensionOptions(id: try container.decode(String.self, forKey: .id))
        case "makeDefaultBrowser":
            self = .makeDefaultBrowser
        case "setLanguage":
            self = .setLanguage(code: try container.decodeIfPresent(String.self, forKey: .code))
        case "restart":
            self = .restart
        case "setCloseWindowShortcut":
            self = .setCloseWindowShortcut(on: try container.decode(Bool.self, forKey: .on))
        case "showTour":
            self = .showTour
        case "library":
            self = .library(action: try container.decode(LibraryAction.self, forKey: .action))
        case "newTab":
            self = .newTab(action: try container.decode(NewTabAction.self, forKey: .action))
        case "findBar":
            self = .findBar(action: try container.decode(FindBarAction.self, forKey: .action))
        case "downloads":
            self = .downloads(action: try container.decode(DownloadsAction.self, forKey: .action))
        case "chat":
            self = .chat(action: try container.decode(ChatAction.self, forKey: .action))
        case "approval":
            self = .approval(action: try container.decode(ApprovalAction.self, forKey: .action))
        case "peek":
            self = .peek(action: try container.decode(PeekAction.self, forKey: .action))
        case "explain":
            self = .explain(action: try container.decode(ExplainAction.self, forKey: .action))
        case "terminalStrip":
            self = .terminalStrip(action: try container.decode(TerminalStripAction.self, forKey: .action))
        case "palette":
            self = .palette(action: try container.decode(PaletteAction.self, forKey: .action))
        case "sidebar":
            self = .sidebar(action: try container.decode(SidebarAction.self, forKey: .action))
        case "run":
            self = .run(command: try container.decode(Command.self, forKey: .command))
        case "answer":
            self = .answer(request: try container.decode(UInt64.self, forKey: .request), choice: try container.decode(UInt32.self, forKey: .choice), values: try container.decode([String].self, forKey: .values))
        case "sheetChanged":
            self = .sheetChanged(request: try container.decode(UInt64.self, forKey: .request), values: try container.decode([String].self, forKey: .values), edited: try container.decode(UInt32.self, forKey: .edited))
        case "ping":
            self = .ping(sequence: try container.decode(UInt64.self, forKey: .sequence))
        case "spaceStrip":
            self = .spaceStrip(action: try container.decode(SpaceStripAction.self, forKey: .action))
        case "toolbar":
            self = .toolbar(action: try container.decode(ToolbarAction.self, forKey: .action))
        case "openSuggestion":
            self = .openSuggestion(index: try container.decode(UInt32.self, forKey: .index))
        case "privateNewTab":
            self = .privateNewTab(action: try container.decode(PrivateNewTabAction.self, forKey: .action))
        case "responsive":
            self = .responsive(tab: try container.decode(UInt64.self, forKey: .tab), action: try container.decode(ResponsiveAction.self, forKey: .action))
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .selectSettingsPane(pane):
            try container.encode("selectSettingsPane", forKey: .type)
            try container.encode(pane, forKey: .pane)
        case .closeSettings:
            try container.encode("closeSettings", forKey: .type)
        case let .setTheme(theme):
            try container.encode("setTheme", forKey: .type)
            try container.encode(theme, forKey: .theme)
        case let .setTabSleep(minutes):
            try container.encode("setTabSleep", forKey: .type)
            try container.encode(minutes, forKey: .minutes)
        case let .setSiteStacks(on):
            try container.encode("setSiteStacks", forKey: .type)
            try container.encode(on, forKey: .on)
        case .clearNeverStacked:
            try container.encode("clearNeverStacked", forKey: .type)
        case let .setNewTabOpensAgent(on):
            try container.encode("setNewTabOpensAgent", forKey: .type)
            try container.encode(on, forKey: .on)
        case let .setSearchEngine(key):
            try container.encode("setSearchEngine", forKey: .type)
            try container.encode(key, forKey: .key)
        case let .setSearchSuggestions(on):
            try container.encode("setSearchSuggestions", forKey: .type)
            try container.encode(on, forKey: .on)
        case .chooseDownloadFolder:
            try container.encode("chooseDownloadFolder", forKey: .type)
        case let .setAskWhereToSave(on):
            try container.encode("setAskWhereToSave", forKey: .type)
            try container.encode(on, forKey: .on)
        case let .setTranslationEngine(engine):
            try container.encode("setTranslationEngine", forKey: .type)
            try container.encode(engine, forKey: .engine)
        case let .setTranslationModel(id):
            try container.encode("setTranslationModel", forKey: .type)
            try container.encode(id, forKey: .id)
        case let .setDefaultZoom(zoom):
            try container.encode("setDefaultZoom", forKey: .type)
            try container.encode(zoom, forKey: .zoom)
        case let .setAutoPictureInPicture(on):
            try container.encode("setAutoPictureInPicture", forKey: .type)
            try container.encode(on, forKey: .on)
        case let .setTerminalEnabled(on):
            try container.encode("setTerminalEnabled", forKey: .type)
            try container.encode(on, forKey: .on)
        case let .setTerminalTheme(theme):
            try container.encode("setTerminalTheme", forKey: .type)
            try container.encode(theme, forKey: .theme)
        case let .setTerminalThemeName(name):
            try container.encode("setTerminalThemeName", forKey: .type)
            try container.encode(name, forKey: .name)
        case let .setTerminalFont(family):
            try container.encode("setTerminalFont", forKey: .type)
            try container.encode(family, forKey: .family)
        case let .setTerminalFontSize(points):
            try container.encode("setTerminalFontSize", forKey: .type)
            try container.encode(points, forKey: .points)
        case let .setTerminalScrollback(megabytes):
            try container.encode("setTerminalScrollback", forKey: .type)
            try container.encode(megabytes, forKey: .megabytes)
        case let .setTerminalOptionAsMeta(on):
            try container.encode("setTerminalOptionAsMeta", forKey: .type)
            try container.encode(on, forKey: .on)
        case let .setTerminalNotify(on):
            try container.encode("setTerminalNotify", forKey: .type)
            try container.encode(on, forKey: .on)
        case let .setTerminalRestoreContent(on):
            try container.encode("setTerminalRestoreContent", forKey: .type)
            try container.encode(on, forKey: .on)
        case let .setTerminalPreventSleep(on):
            try container.encode("setTerminalPreventSleep", forKey: .type)
            try container.encode(on, forKey: .on)
        case let .setContentBlocking(on):
            try container.encode("setContentBlocking", forKey: .type)
            try container.encode(on, forKey: .on)
        case let .setCookieConsent(on):
            try container.encode("setCookieConsent", forKey: .type)
            try container.encode(on, forKey: .on)
        case let .setHttpsOnly(on):
            try container.encode("setHttpsOnly", forKey: .type)
            try container.encode(on, forKey: .on)
        case let .blockSiteAgain(profile, domain):
            try container.encode("blockSiteAgain", forKey: .type)
            try container.encode(profile, forKey: .profile)
            try container.encode(domain, forKey: .domain)
        case .updateFilterLists:
            try container.encode("updateFilterLists", forKey: .type)
        case .clearBrowsingData:
            try container.encode("clearBrowsingData", forKey: .type)
        case let .setAgentConfirmsRiskyOnly(on):
            try container.encode("setAgentConfirmsRiskyOnly", forKey: .type)
            try container.encode(on, forKey: .on)
        case let .setAgentConnections(on):
            try container.encode("setAgentConnections", forKey: .type)
            try container.encode(on, forKey: .on)
        case let .setAgentDefaultSpace(space):
            try container.encode("setAgentDefaultSpace", forKey: .type)
            try container.encode(space, forKey: .space)
        case .addQuickPrompt:
            try container.encode("addQuickPrompt", forKey: .type)
        case .addRecipe:
            try container.encode("addRecipe", forKey: .type)
        case .tourContinue:
            try container.encode("tourContinue", forKey: .type)
        case .tourBack:
            try container.encode("tourBack", forKey: .type)
        case .tourEnd:
            try container.encode("tourEnd", forKey: .type)
        case let .tourImport(source, profile):
            try container.encode("tourImport", forKey: .type)
            try container.encode(source, forKey: .source)
            try container.encode(profile, forKey: .profile)
        case .tourOpenFullDiskAccess:
            try container.encode("tourOpenFullDiskAccess", forKey: .type)
        case let .tourRegisterClient(client):
            try container.encode("tourRegisterClient", forKey: .type)
            try container.encode(client, forKey: .client)
        case let .setPermissionDefault(permission, deny):
            try container.encode("setPermissionDefault", forKey: .type)
            try container.encode(permission, forKey: .permission)
            try container.encode(deny, forKey: .deny)
        case let .showPermissionsOfSpace(space):
            try container.encode("showPermissionsOfSpace", forKey: .type)
            try container.encode(space, forKey: .space)
        case let .setSitePermission(space, origin, permission, choice):
            try container.encode("setSitePermission", forKey: .type)
            try container.encode(space, forKey: .space)
            try container.encode(origin, forKey: .origin)
            try container.encode(permission, forKey: .permission)
            try container.encode(choice, forKey: .choice)
        case let .forgetSitePermissions(space, origin):
            try container.encode("forgetSitePermissions", forKey: .type)
            try container.encode(space, forKey: .space)
            try container.encode(origin, forKey: .origin)
        case .addExtensionFromStore:
            try container.encode("addExtensionFromStore", forKey: .type)
        case .addExtensionFromFile:
            try container.encode("addExtensionFromFile", forKey: .type)
        case let .addSafariExtension(path):
            try container.encode("addSafariExtension", forKey: .type)
            try container.encode(path, forKey: .path)
        case let .removeExtension(id):
            try container.encode("removeExtension", forKey: .type)
            try container.encode(id, forKey: .id)
        case let .reviewExtensionUpdate(id):
            try container.encode("reviewExtensionUpdate", forKey: .type)
            try container.encode(id, forKey: .id)
        case let .setExtensionEnabled(id, on):
            try container.encode("setExtensionEnabled", forKey: .type)
            try container.encode(id, forKey: .id)
            try container.encode(on, forKey: .on)
        case let .chooseExtensionProfiles(id):
            try container.encode("chooseExtensionProfiles", forKey: .type)
            try container.encode(id, forKey: .id)
        case let .setExtensionPrivate(id, on):
            try container.encode("setExtensionPrivate", forKey: .type)
            try container.encode(id, forKey: .id)
            try container.encode(on, forKey: .on)
        case let .setExtensionPinned(id, on):
            try container.encode("setExtensionPinned", forKey: .type)
            try container.encode(id, forKey: .id)
            try container.encode(on, forKey: .on)
        case let .setExtensionSiteAccess(id, limited):
            try container.encode("setExtensionSiteAccess", forKey: .type)
            try container.encode(id, forKey: .id)
            try container.encode(limited, forKey: .limited)
        case let .removeExtensionSite(id, host):
            try container.encode("removeExtensionSite", forKey: .type)
            try container.encode(id, forKey: .id)
            try container.encode(host, forKey: .host)
        case let .openExtensionOptions(id):
            try container.encode("openExtensionOptions", forKey: .type)
            try container.encode(id, forKey: .id)
        case .makeDefaultBrowser:
            try container.encode("makeDefaultBrowser", forKey: .type)
        case let .setLanguage(code):
            try container.encode("setLanguage", forKey: .type)
            try container.encodeIfPresent(code, forKey: .code)
        case .restart:
            try container.encode("restart", forKey: .type)
        case let .setCloseWindowShortcut(on):
            try container.encode("setCloseWindowShortcut", forKey: .type)
            try container.encode(on, forKey: .on)
        case .showTour:
            try container.encode("showTour", forKey: .type)
        case let .library(action):
            try container.encode("library", forKey: .type)
            try container.encode(action, forKey: .action)
        case let .newTab(action):
            try container.encode("newTab", forKey: .type)
            try container.encode(action, forKey: .action)
        case let .findBar(action):
            try container.encode("findBar", forKey: .type)
            try container.encode(action, forKey: .action)
        case let .downloads(action):
            try container.encode("downloads", forKey: .type)
            try container.encode(action, forKey: .action)
        case let .chat(action):
            try container.encode("chat", forKey: .type)
            try container.encode(action, forKey: .action)
        case let .approval(action):
            try container.encode("approval", forKey: .type)
            try container.encode(action, forKey: .action)
        case let .peek(action):
            try container.encode("peek", forKey: .type)
            try container.encode(action, forKey: .action)
        case let .explain(action):
            try container.encode("explain", forKey: .type)
            try container.encode(action, forKey: .action)
        case let .terminalStrip(action):
            try container.encode("terminalStrip", forKey: .type)
            try container.encode(action, forKey: .action)
        case let .palette(action):
            try container.encode("palette", forKey: .type)
            try container.encode(action, forKey: .action)
        case let .sidebar(action):
            try container.encode("sidebar", forKey: .type)
            try container.encode(action, forKey: .action)
        case let .run(command):
            try container.encode("run", forKey: .type)
            try container.encode(command, forKey: .command)
        case let .answer(request, choice, values):
            try container.encode("answer", forKey: .type)
            try container.encode(request, forKey: .request)
            try container.encode(choice, forKey: .choice)
            try container.encode(values, forKey: .values)
        case let .sheetChanged(request, values, edited):
            try container.encode("sheetChanged", forKey: .type)
            try container.encode(request, forKey: .request)
            try container.encode(values, forKey: .values)
            try container.encode(edited, forKey: .edited)
        case let .ping(sequence):
            try container.encode("ping", forKey: .type)
            try container.encode(sequence, forKey: .sequence)
        case let .spaceStrip(action):
            try container.encode("spaceStrip", forKey: .type)
            try container.encode(action, forKey: .action)
        case let .toolbar(action):
            try container.encode("toolbar", forKey: .type)
            try container.encode(action, forKey: .action)
        case let .openSuggestion(index):
            try container.encode("openSuggestion", forKey: .type)
            try container.encode(index, forKey: .index)
        case let .privateNewTab(action):
            try container.encode("privateNewTab", forKey: .type)
            try container.encode(action, forKey: .action)
        case let .responsive(tab, action):
            try container.encode("responsive", forKey: .type)
            try container.encode(tab, forKey: .tab)
            try container.encode(action, forKey: .action)
        }
    }
}
