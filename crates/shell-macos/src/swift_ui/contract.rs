// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Types passed between Rust and the Swift UI, as JSON. Each type is declared once here; the
//! `contract!` macro also produces its Swift `Codable` declaration, which a test writes to
//! `swift/UI/Generated/Contract.swift`.

#[cfg(test)]
use std::fmt::Write as _;

/// The Swift spelling of a contract field's type.
#[cfg(test)]
pub(crate) trait SwiftType {
    fn swift() -> String;
}

macro_rules! swift_primitive {
    ($($rust:ty => $swift:literal),* $(,)?) => {
        $(#[cfg(test)]
        impl SwiftType for $rust {
            fn swift() -> String { $swift.to_owned() }
        })*
    };
}

swift_primitive!(String => "String", bool => "Bool", u32 => "UInt32", u64 => "UInt64", i64 => "Int64", f64 => "Double");

#[cfg(test)]
impl<T: SwiftType> SwiftType for Vec<T> {
    fn swift() -> String {
        format!("[{}]", T::swift())
    }
}

#[cfg(test)]
impl<T: SwiftType> SwiftType for Option<T> {
    fn swift() -> String {
        format!("{}?", T::swift())
    }
}

/// `snake_case` or `PascalCase` to `lowerCamelCase`, as serde's `camelCase` spells it.
#[cfg(test)]
fn camel(name: &str) -> String {
    let mut out = String::new();
    let mut upper = false;
    for (index, c) in name.chars().enumerate() {
        if c == '_' {
            upper = true;
        } else if index == 0 {
            out.extend(c.to_lowercase());
        } else if upper {
            out.extend(c.to_uppercase());
            upper = false;
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
fn swift_struct(name: &str, fields: &[(&str, String)]) -> String {
    let mut out = format!("nonisolated public struct {name}: Codable, Hashable, Sendable {{\n");
    for (field, ty) in fields {
        let _ = writeln!(out, "    public var {}: {ty}", camel(field));
    }
    let parameters: Vec<String> = fields
        .iter()
        .map(|(field, ty)| format!("{}: {ty}", camel(field)))
        .collect();
    let _ = writeln!(out, "\n    public init({}) {{", parameters.join(", "));
    for (field, _) in fields {
        let field = camel(field);
        let _ = writeln!(out, "        self.{field} = {field}");
    }
    out += "    }\n}\n";
    out
}

/// A Swift enum with associated values, coded like serde's internally tagged enum
/// (`{"type": "variantName", "field": …}`).
#[cfg(test)]
fn swift_enum(name: &str, variants: &[(&str, Vec<(&str, String)>)]) -> String {
    let mut out = format!("nonisolated public enum {name}: Codable, Hashable, Sendable {{\n");
    for (variant, fields) in variants {
        let case = camel(variant);
        if fields.is_empty() {
            let _ = writeln!(out, "    case {case}");
        } else {
            let fields: Vec<String> = fields
                .iter()
                .map(|(field, ty)| format!("{}: {ty}", camel(field)))
                .collect();
            let _ = writeln!(out, "    case {case}({})", fields.join(", "));
        }
    }
    let mut keys: Vec<String> = variants
        .iter()
        .flat_map(|(_, fields)| fields.iter().map(|(field, _)| camel(field)))
        .collect();
    keys.sort();
    keys.dedup();
    keys.insert(0, "type".to_owned());
    let _ = writeln!(
        out,
        "\n    private enum CodingKeys: String, CodingKey {{\n        case {}\n    }}",
        keys.join(", ")
    );

    out += "\n    public init(from decoder: any Decoder) throws {\n";
    out += "        let container = try decoder.container(keyedBy: CodingKeys.self)\n";
    out += "        switch try container.decode(String.self, forKey: .type) {\n";
    for (variant, fields) in variants {
        let case = camel(variant);
        let _ = writeln!(out, "        case \"{case}\":");
        if fields.is_empty() {
            let _ = writeln!(out, "            self = .{case}");
        } else {
            let values: Vec<String> = fields
                .iter()
                .map(|(field, ty)| {
                    let key = camel(field);
                    match ty.strip_suffix('?') {
                        Some(inner) => format!(
                            "{key}: try container.decodeIfPresent({inner}.self, forKey: .{key})"
                        ),
                        None => format!("{key}: try container.decode({ty}.self, forKey: .{key})"),
                    }
                })
                .collect();
            let _ = writeln!(out, "            self = .{case}({})", values.join(", "));
        }
    }
    out += "        case let other:\n";
    out += "            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: \"unknown \\(other)\")\n";
    out += "        }\n    }\n";

    out += "\n    public func encode(to encoder: any Encoder) throws {\n";
    out += "        var container = encoder.container(keyedBy: CodingKeys.self)\n";
    out += "        switch self {\n";
    for (variant, fields) in variants {
        let case = camel(variant);
        if fields.is_empty() {
            let _ = writeln!(out, "        case .{case}:");
        } else {
            let bindings: Vec<String> = fields.iter().map(|(field, _)| camel(field)).collect();
            let _ = writeln!(out, "        case let .{case}({}):", bindings.join(", "));
        }
        let _ = writeln!(
            out,
            "            try container.encode(\"{case}\", forKey: .type)"
        );
        for (field, ty) in fields {
            let key = camel(field);
            let method = if ty.ends_with('?') {
                "encodeIfPresent"
            } else {
                "encode"
            };
            let _ = writeln!(
                out,
                "            try container.{method}({key}, forKey: .{key})"
            );
        }
    }
    out += "        }\n    }\n}\n";
    out
}

macro_rules! contract {
    (
        structs { $( $(#[$smeta:meta])* struct $name:ident { $( $(#[$fmeta:meta])* $field:ident : $ty:ty ),* $(,)? } )* }
        enums { $( $(#[$emeta:meta])* enum $ename:ident { $( $(#[$vmeta:meta])* $variant:ident $( { $( $vfield:ident : $vty:ty ),* $(,)? } )? ),* $(,)? } )* }
    ) => {
        $(
            #[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
            #[serde(rename_all = "camelCase")]
            $(#[$smeta])*
            pub(crate) struct $name { $( $(#[$fmeta])* pub(crate) $field: $ty, )* }

            #[cfg(test)]
            impl SwiftType for $name {
                fn swift() -> String { stringify!($name).to_owned() }
            }
        )*
        $(
            #[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
            #[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
            $(#[$emeta])*
            pub(crate) enum $ename { $( $(#[$vmeta])* $variant $( { $( $vfield: $vty ),* } )?, )* }

            #[cfg(test)]
            impl SwiftType for $ename {
                fn swift() -> String { stringify!($ename).to_owned() }
            }
        )*

        /// The Swift declarations of every contract type.
        #[cfg(test)]
        pub(crate) fn swift_source() -> String {
            let mut out = String::from(concat!(
                "// This Source Code Form is subject to the terms of the Mozilla Public\n",
                "// License, v. 2.0. If a copy of the MPL was not distributed with this\n",
                "// file, You can obtain one at https://mozilla.org/MPL/2.0/.\n\n",
                "// Generated from src/swift_ui/contract.rs by `cargo test`; do not edit.\n\n",
                "import Foundation\n",
            ));
            $(
                out += "\n";
                out += &swift_struct(stringify!($name), &[ $( (stringify!($field), <$ty as SwiftType>::swift()) ),* ]);
            )*
            $(
                out += "\n";
                out += &swift_enum(stringify!($ename), &[ $( (stringify!($variant), vec![ $( $( (stringify!($vfield), <$vty as SwiftType>::swift()) ),* )? ]) ),* ]);
            )*
            out
        }
    };
}

contract! {
    structs {
    /// The values of the window's glass, for the design gallery's sample of it.
    struct WindowGlassValues {
        light: WindowGlassTheme,
        dark: WindowGlassTheme,
    }

    struct WindowGlassTheme {
        active: WindowGlassState,
        inactive: WindowGlassState,
        /// The frame with Reduce Transparency, as white.
        opaque_white: f64,
    }

    /// How much of the window color is where, as alpha.
    struct WindowGlassState {
        /// Under the glass.
        layer: f64,
        /// Under the glass with Increase Contrast.
        increased_contrast_layer: f64,
        /// On the glass, under a panel of content.
        panel: f64,
    }

    struct LanguageChoice {
        code: String,
        name: String,
    }

    struct GeneralSnapshot {
        is_default_browser: bool,
        /// False in a temporary profile: the language is a per-user setting.
        language_editable: bool,
        chosen_language: Option<String>,
        languages: Vec<LanguageChoice>,
        restart_needed: bool,
        close_window_shortcut: bool,
    }

    struct AppearanceSnapshot {
        theme: ThemeChoice,
    }

    struct TabsSnapshot {
        /// 0 is never.
        sleep_minutes: u64,
        sleep_choices: Vec<u64>,
        site_stacks: bool,
        /// Sites never grouped, in the order they were added.
        never_stacked: Vec<String>,
        new_tab_opens_agent: bool,
    }

    /// A search engine: its key and its name (a proper name, not translated).
    struct SearchEngineChoice {
        key: String,
        name: String,
    }

    /// A model an agent can translate with: its ID and its name (a proper name).
    struct ModelChoice {
        id: String,
        name: String,
    }

    struct SiteZoom {
        host: String,
        zoom: f64,
    }

    struct BrowsingSnapshot {
        search_engines: Vec<SearchEngineChoice>,
        search_engine: String,
        search_suggestions: bool,
        /// The folder, abbreviated with a tilde.
        download_folder: String,
        ask_where_to_save: bool,
        translation_engine: TranslationEngineChoice,
        /// Empty unless an agent translates.
        translation_models: Vec<ModelChoice>,
        translation_model: String,
        zoom_levels: Vec<f64>,
        default_zoom: f64,
        /// Sites with their own zoom, by host.
        site_zooms: Vec<SiteZoom>,
        auto_picture_in_picture: bool,
    }

    struct TerminalSnapshot {
        enabled: bool,
        theme: TerminalThemeChoice,
        /// Empty leaves the Ghostty config's, as do the zero sizes below.
        theme_name: String,
        font_family: String,
        font_size: u32,
        font_sizes: Vec<u32>,
        scrollback_megabytes: u32,
        scrollback_sizes: Vec<u32>,
        option_as_meta: bool,
        notify_finished: bool,
        restore_content: bool,
        prevent_sleep: bool,
    }

    /// A site where blocking was turned off, in the profile it belongs to.
    struct UnblockedSite {
        profile: String,
        /// Set when there are several profiles.
        profile_name: Option<String>,
        domain: String,
    }

    struct FilterListStatus {
        name: String,
        /// When it was last downloaded, formatted for the UI language.
        updated: Option<String>,
        downloading: bool,
        failed: bool,
    }

    struct PrivacySnapshot {
        content_blocking: bool,
        cookie_consent: bool,
        https_only: bool,
        unblocked: Vec<UnblockedSite>,
        filter_lists: Vec<FilterListStatus>,
        /// The latest update of any list, formatted.
        filter_lists_updated: Option<String>,
        filter_lists_downloading: bool,
    }

    /// A space to choose, with its label (its name, and its profile's when there are several).
    struct SpaceChoice {
        id: String,
        label: String,
    }

    /// A choice for the `NOCTIS_CONNECT_SPACE` line, and the line to copy.
    struct ConnectTargetRow {
        /// Names the space, or the profile it would be created in, however the list changes.
        key: String,
        target: ConnectTargetKind,
        line: String,
    }

    struct AgentClientRow {
        key: String,
        /// The program's name (a proper name).
        title: String,
        /// The file Noctis is registered in.
        location: String,
        state: AgentClientState,
    }

    /// A program approved to connect to a space.
    struct ApprovedClientRow {
        key: String,
        name: String,
        path: String,
        space: String,
        /// None when the space no longer exists.
        space_label: Option<String>,
    }

    struct QuickPromptRow {
        id: String,
        name: String,
        text: String,
        target: QuickPromptTarget,
        delivery: QuickPromptDelivery,
    }

    struct RecipeRow {
        id: String,
        name: String,
        prompt: String,
        /// None when the space was removed.
        space_label: Option<String>,
        /// The agent's name (a proper name).
        agent: String,
        schedule: RecipeSchedule,
        /// Running asks for the prompt's variables first.
        asks_variables: bool,
    }

    struct AgentSettingsSnapshot {
        confirms_risky_only: bool,
        connections_allowed: bool,
        spaces: Vec<SpaceChoice>,
        default_space: String,
        connect_targets: Vec<ConnectTargetRow>,
        /// The index of the default space among `connect_targets`.
        connect_target: u32,
        /// Registering is off in test builds, so the user's agents keep their settings.
        test_build: bool,
        clients: Vec<AgentClientRow>,
        approved: Vec<ApprovedClientRow>,
        prompts: Vec<QuickPromptRow>,
        recipes: Vec<RecipeRow>,
    }

    /// A newer version held back because it asks for more access. Sites and permissions are
    /// manifest text already made into single short lines.
    struct HeldExtensionUpdate {
        version: String,
        sites: Vec<String>,
        permissions: Vec<String>,
    }

    struct ExtensionRow {
        id: String,
        /// None when the extension could not be read.
        name: Option<String>,
        version: String,
        description: Option<String>,
        /// Its icon as base64 PNG.
        icon_png: Option<String>,
        source: ExtensionSource,
        load_error: Option<String>,
        /// Permissions Noctis does not support, as single short lines.
        unsupported: Vec<String>,
        held_update: Option<HeldExtensionUpdate>,
        profiles: ExtensionProfiles,
        /// On in private windows.
        in_private: bool,
        /// None reaches every site it requests.
        allowed_sites: Option<Vec<String>>,
        pinned: bool,
        has_options: bool,
    }

    struct TourImportSource {
        name: String,
    }

    /// A chat agent and whether its program was found; None while still looking.
    struct TourChatAgent {
        title: String,
        found: Option<bool>,
    }

    struct TourClient {
        key: String,
        title: String,
        location: String,
        registered: bool,
    }

    /// The tour's step and the values its controls show. Import summaries and failures come as
    /// text made by the importer, which settings share.
    struct TourSnapshot {
        /// Shown instead of the first browser window.
        first: bool,
        step: u32,
        steps: u32,
        sources: Vec<TourImportSource>,
        /// The profiles to import into, when there are several.
        profiles: Vec<String>,
        import_status: Option<TourImportStatus>,
        theme: ThemeChoice,
        engines: Vec<SearchEngineChoice>,
        engine: String,
        content_blocking: bool,
        cookie_consent: bool,
        chat_agents: Vec<TourChatAgent>,
        clients: Vec<TourClient>,
        /// A test build cannot register clients.
        test_build: bool,
        terminal_enabled: bool,
    }

    /// A page in history (`time` is the last visit) or a bookmark (`time` is when it was added),
    /// in Unix seconds. When grouping by site, a heading: `title` is the site without `www.`,
    /// `pages` the number of its pages, which follow it.
    struct LibraryRow {
        url: String,
        title: String,
        time: i64,
        pages: Option<u32>,
    }

    /// The History or Bookmarks window: the loaded rows for the current search, period and
    /// grouping. History loads in pages as the list scrolls; grouping loads it all.
    struct LibrarySnapshot {
        kind: LibraryKind,
        rows: Vec<LibraryRow>,
        grouped: bool,
        period: HistoryPeriod,
        /// Every row for the search and period is loaded.
        complete: bool,
        /// Changes when a new search, period or grouping starts the list again from the top.
        generation: u64,
        /// Changes each time the window is shown, which focuses the search field.
        shown: u64,
        /// The UI language with the user's region, for dates.
        locale: String,
        /// The saved column widths and order, as the screen wrote them.
        columns: Option<String>,
    }

    /// A shortcut on the new tab page. `icon` is the site's icon file as base64, in a format
    /// NSImage reads.
    struct NewTabShortcut {
        title: String,
        url: String,
        icon: Option<String>,
    }

    /// A recently closed tab on the new tab page: the ID it got when it closed, the title (else
    /// the URL) and the URL cut for showing, `time` already formatted, `icon` the favicon as
    /// base64 PNG.
    struct NewTabClosedTab {
        closed: u64,
        title: String,
        url: String,
        time: String,
        icon: Option<String>,
    }

    struct SheetRadio {
        title: String,
        enabled: bool,
    }

    /// One set of radio buttons; `selected` is chosen when the chosen one is disabled here.
    struct SheetRadioGroup {
        options: Vec<SheetRadio>,
        selected: u32,
    }

    /// The choice at `item` has one of the `selected` options.
    struct SheetCondition {
        item: u32,
        selected: Vec<u32>,
    }

    /// A button of a confirmation sheet, which answers with `choice`. Buttons are listed in the
    /// order they are shown, the default last.
    struct SheetButton {
        choice: u32,
        title: String,
        /// Drawn as an action that cannot be undone.
        destructive: bool,
    }

    /// Which button (by its choice) the keys answer. Rust decides them for each kind of sheet;
    /// Swift only follows them.
    struct SheetKeys {
        /// The button Return and Enter press; `None` when they do nothing.
        on_return: Option<u32>,
        /// The button Esc presses.
        on_escape: u32,
        /// The button keyboard focus starts on.
        focus: u32,
    }

    /// A confirmation shown as a sheet on a browser window, answered once through `request`.
    /// The answer's `choice` is the button's, plus `SHEET_CHECKED` while `checkbox` is on.
    /// `lines` are shown whole, one per line; text from pages or programs is already cut to one
    /// line, and in a fixed-width font with `code`. `items` is the form; focus starts in its
    /// field number `focus_field` when it has fields.
    struct Sheet {
        request: u64,
        title: String,
        message: String,
        lines: Vec<String>,
        code: bool,
        buttons: Vec<SheetButton>,
        keys: SheetKeys,
        checkbox: Option<String>,
        items: Vec<SheetItem>,
        /// Labels titled items in a column beside their controls.
        columns: bool,
        focus_field: u32,
        /// The most height the sheet may take: its parent's, or the screen's; the list of
        /// `lines` grows until the sheet reaches it.
        room: f64,
        /// Shown beside the title (an extension's icon), as base64 PNG.
        icon: Option<String>,
        /// "?" buttons beside fields.
        helps: Vec<SheetHelp>,
        /// Set for a form Rust checks as it is filled in: how it starts. Each change by the user
        /// is sent as `SheetChanged` and answered with the new state.
        live: Option<SheetState>,
    }

    /// The "?" beside item `item`; `label` is what VoiceOver calls it.
    struct SheetHelp {
        item: u32,
        label: String,
        text: String,
    }

    /// A text for item `item`.
    struct SheetValue {
        item: u32,
        value: String,
    }

    /// How a checked form looks: the values Rust fills in, the problems under fields, the items
    /// not shown, whether the confirming button can be pressed, and the item focus moves to.
    struct SheetState {
        set: Vec<SheetValue>,
        errors: Vec<SheetValue>,
        hidden: Vec<u32>,
        can_confirm: bool,
        focus: Option<u32>,
    }

    struct NewTabSnapshot {
        /// The tab the page stands for; another tab's page starts with an empty field.
        tab: u64,
        /// The default search engine's name, for the field's placeholder.
        engine: String,
        /// False in private windows, which show only the search field.
        has_space: bool,
        shortcuts: Vec<NewTabShortcut>,
        /// Room for another shortcut.
        can_add: bool,
        closed: Vec<NewTabClosedTab>,
    }

    /// One tab row of the sidebar.
    struct SidebarTab {
        id: u64,
        /// The title, without the site group's name when it is in one.
        label: String,
        active: bool,
        /// The key of its favicon in `SidebarIcon`s sent so far; 0 for the default icon.
        icon: u64,
        pinned: bool,
        /// An agent operates it or its conversation is working: shows the blinking dot.
        busy: bool,
        muted: bool,
        playing: bool,
        /// The favicon's leading inset (tabs in folders and site groups are indented).
        indent: f64,
    }

    /// A favicon, sent once; rows refer to it by `key`.
    struct SidebarIcon {
        key: u64,
        /// 32 pixels wide, as base64 PNG.
        png: String,
    }

    /// What the sidebar's list shows: its rows in order, and the content of each tab row.
    struct SidebarSnapshot {
        seq: u64,
        rows: Vec<SidebarRow>,
        tabs: Vec<SidebarTab>,
        /// Favicons not sent before. A full snapshot is followed by dropping keys no row uses.
        icons: Vec<SidebarIcon>,
        compact: bool,
    }

    /// Tab rows whose content changed; the rows and their order did not.
    struct SidebarTabsChange {
        seq: u64,
        tabs: Vec<SidebarTab>,
        icons: Vec<SidebarIcon>,
    }

    struct PermissionDefaultRow {
        permission: PermissionKind,
        deny: bool,
    }

    /// One origin's decisions, in the order of `SitePermissionsSnapshot::kinds`.
    struct SitePermissionRow {
        origin: String,
        /// UNIX seconds, for sorting.
        last_used: Option<i64>,
        last_used_text: Option<String>,
        choices: Vec<PermissionChoice>,
    }

    /// The site permissions of the chosen space's profile, and the space's own agent permissions.
    struct SitePermissionsSnapshot {
        defaults: Vec<PermissionDefaultRow>,
        spaces: Vec<SpaceChoice>,
        space: String,
        space_name: String,
        kinds: Vec<PermissionKind>,
        sites: Vec<SitePermissionRow>,
    }

    /// A Safari extension found in an installed app.
    struct SafariExtension {
        name: String,
        path: String,
    }

    struct ExtensionsSnapshot {
        extensions: Vec<ExtensionRow>,
        safari: Vec<SafariExtension>,
    }

    /// Scrolls to a section of the shown pane (a `noctis://settings/<pane>#<section>` link).
    /// `nonce` changes for each request, so the same section can be revealed again.
    struct SettingsReveal {
        section: String,
        nonce: u64,
    }

    /// The settings screen: the shown pane and the values of every pane built in Swift.
    struct SettingsSnapshot {
        pane: SettingsPane,
        nav: SettingsNav,
        /// Height at the top of the pane that a confirmation covers; the pane starts below it.
        covered_top: f64,
        /// Changes each time settings are asked for, which starts the screen over: no search.
        opening: u64,
        reveal: Option<SettingsReveal>,
        general: GeneralSnapshot,
        appearance: AppearanceSnapshot,
        tabs: TabsSnapshot,
        browsing: BrowsingSnapshot,
        terminal: TerminalSnapshot,
        privacy: PrivacySnapshot,
        agent: AgentSettingsSnapshot,
        extensions: ExtensionsSnapshot,
        site_permissions: SitePermissionsSnapshot,
    }

    struct SwitcherRow {
        id: u64,
        title: String,
        /// The favicon as base64 PNG; none for a page without one.
        icon: Option<String>,
    }

    /// The tabs listed while ⌃ is held, most recently used first.
    struct SwitcherSnapshot {
        rows: Vec<SwitcherRow>,
        selected: u64,
        max_rows: u32,
    }

    struct FindBarSnapshot {
        /// The text searched for, put in the field when `revision` changes (⌘E).
        query: String,
        revision: u64,
        count: String,
        case_sensitive: bool,
    }

    /// The progress ring on the downloads button; none while nothing runs.
    struct DownloadRingSnapshot {
        fraction: Option<f64>,
    }

    /// `status` is already formatted, `icon` base64 PNG; `dimmed` when the file is gone or was
    /// never finished.
    struct DownloadRow {
        id: u64,
        name: String,
        status: String,
        icon: Option<String>,
        dimmed: bool,
        can_open: bool,
        running: bool,
        fraction: Option<f64>,
        controls: Vec<DownloadControl>,
    }

    struct DownloadsSnapshot {
        rows: Vec<DownloadRow>,
    }

    /// A tab attached to the next message.
    struct ChatChip {
        key: u64,
        title: String,
        tooltip: String,
    }

    /// The bar above the conversation.
    struct ChatHeaderSnapshot {
        title: String,
        /// No conversation is shown yet.
        empty: bool,
        /// The hidden tabs button's label; `None` while there are none.
        hidden_tabs: Option<String>,
    }

    /// The box around the message input, which AppKit draws.
    struct ChatComposerSnapshot {
        /// The conversation shown, so a press names the one it was made for.
        session: Option<u64>,
        /// Conversations of external agents take no input.
        read_only: bool,
        busy: bool,
        has_text: bool,
        chips: Vec<ChatChip>,
    }

    /// The confirmation shown in the bar at the top of the page.
    struct ApprovalBarSnapshot {
        /// Changes with every confirmation put in the bar; presses and reports name it.
        shown: u64,
        text: String,
        /// Allowing records a site permission.
        per_site: bool,
        /// Rust found that the text does not fit, so the second button cannot allow.
        cut_off: bool,
        /// The wait before the buttons take a click has passed.
        armed: bool,
        /// The bar is too narrow for one row: the text goes above the buttons.
        stacked: bool,
        /// The buttons of a stacked bar do not fit side by side either.
        column: bool,
        max_lines: u32,
    }

    /// The buttons of the link preview's header.
    struct PeekControlsSnapshot {
        /// The header's height, which the buttons are centered in.
        height: f64,
    }

    /// The popover that explains the selected text.
    struct ExplainSnapshot {
        /// The explanation, or why there is none.
        text: String,
        busy: bool,
    }

    /// A terminal of the space, in the strip above the bottom terminal.
    struct TerminalStripItem {
        id: u64,
        title: String,
        tooltip: String,
        selected: bool,
        working: bool,
        attention: bool,
    }

    struct TerminalStripSnapshot {
        items: Vec<TerminalStripItem>,
        /// Whether there is a space to add a terminal to.
        can_add: bool,
    }

    /// A device of the responsive design bar; a line separates the `group`s.
    struct ResponsiveDevice {
        label: String,
        group: u32,
    }

    /// The responsive design bar of the active tab `tab`. Each snapshot refills the size fields.
    struct ResponsiveSnapshot {
        tab: u64,
        devices: Vec<ResponsiveDevice>,
        /// The name shown for a size entered by hand.
        custom: String,
        /// `None` for a size entered by hand.
        device: Option<u32>,
        width: String,
        height: String,
        scales: Vec<String>,
        scale: u32,
        mobile: bool,
    }

    struct LinkStatusSnapshot {
        /// The link's URL, already cut to fit.
        text: String,
    }

    struct NoticeSnapshot {
        symbol: String,
        tone: NoticeTone,
        text: String,
    }

    /// One result of the command palette. `id` is new for every list of results.
    struct PaletteRow {
        id: u64,
        symbol: String,
        title: String,
        detail: String,
    }

    struct PaletteSnapshot {
        /// Changes with every list of results, so an action names the list it was made from.
        generation: u64,
        /// The text the results are for.
        query: String,
        /// The field's icon, which shows the scope.
        symbol: String,
        rows: Vec<PaletteRow>,
        /// Whether a result opens a page, so the modifiers for opening are shown.
        opens_pages: bool,
    }

    /// The row of space dots at the bottom of the sidebar, with the line naming the current
    /// space's profile above it (`profile`, while there are several profiles) and New Space after
    /// it (`shows_add`). `shown` is false in a private window and in the narrow sidebar.
    struct SpaceStrip {
        dots: Vec<StripDot>,
        profile: Option<String>,
        /// What VoiceOver reads for the profile line.
        profile_label: String,
        shows_add: bool,
        shown: bool,
    }

    /// A dot for a space, or for a profile that lists all its spaces (`profile_dot`). `group` is
    /// its profile; `gap` puts the room between two profiles before it; `label` is its tooltip,
    /// which names its mark; `drags` when it can be dragged among its profile's spaces.
    struct StripDot {
        key: String,
        group: String,
        profile_dot: bool,
        label: String,
        current: bool,
        mark: SidebarDot,
        gap: bool,
        drags: bool,
    }

    /// A row of toolbar buttons (one toolbar item).
    struct ToolbarButtons {
        buttons: Vec<ToolbarButton>,
        /// Between buttons, unless a button sets its own `space_after`.
        spacing: f64,
    }

    /// A toolbar button: an SF Symbol (`symbol`) or an image (`icon`, PNG in base64, not
    /// tinted). `label` is what VoiceOver reads, `tooltip` the tooltip.
    struct ToolbarButton {
        id: String,
        symbol: Option<String>,
        icon: Option<String>,
        label: String,
        tooltip: String,
        enabled: bool,
        on: bool,
        hidden: bool,
        space_after: Option<f64>,
    }

    /// The address bar's content around its text field: the lock (`security`) and the buttons
    /// at the trailing end, in order.
    struct AddressBar {
        security: Option<AddressIcon>,
        buttons: Vec<AddressIcon>,
    }

    struct AddressIcon {
        id: String,
        symbol: String,
        label: String,
        tooltip: String,
        tint: AddressTint,
    }

    /// The address bar's suggestions, and the one chosen with the arrow keys.
    struct Suggestions {
        rows: Vec<SuggestionRow>,
        selected: Option<u32>,
    }

    /// A suggestion: its kind's symbol (`description` is what VoiceOver reads for it), its title
    /// and the dimmed text after it.
    struct SuggestionRow {
        symbol: String,
        description: String,
        title: String,
        detail: String,
    }

    /// The New Tab row at the top of a private window's sidebar; `compact` hides its title.
    struct PrivateNewTab {
        title: String,
        compact: bool,
    }
    }

    enums {
    enum FindBarAction {
        Query { text: String },
        Next { backward: bool },
        ToggleCase,
        Close,
    }

    enum DownloadControl {
        Open,
        Reveal,
        Cancel,
        Pause,
        Resume,
        Retry,
    }

    /// What the user did in the downloads popover, and the height its content wants.
    enum DownloadsAction {
        Press { id: u64, control: DownloadControl },
        ShowAll,
        Resized { height: f64 },
    }

    /// A menu of the agent column, which Rust builds when it is opened.
    enum ChatMenu {
        Sessions,
        NewChat,
        HiddenTabs,
        More,
        Attach,
    }

    /// `x` and `y` are where the menu opens, from the view's top left.
    enum ChatAction {
        Menu { menu: ChatMenu, x: f64, y: f64 },
        Send { session: Option<u64> },
        Stop { session: u64 },
        Detach { key: u64 },
    }

    enum ApprovalChoice {
        Deny,
        Allow,
        /// Opens the confirmation in the agent column.
        Read,
    }

    enum ApprovalAction {
        Press { shown: u64, choice: ApprovalChoice },
        /// Whether the whole text is on screen in a bar of `width` by `height`.
        Fit { shown: u64, width: f64, height: f64, fits: bool },
    }

    enum PeekAction {
        OpenInTab,
        Close,
    }

    /// What the user did in the explanation popover, and the height its content wants.
    enum ExplainAction {
        ContinueInChat,
        Resized { height: f64 },
    }

    enum TerminalStripAction {
        Select { id: u64 },
        Close { id: u64 },
        New,
    }

    enum NoticeTone {
        Done,
        Hint,
        Failed,
    }

    enum PaletteAction {
        Query { text: String },
        /// Runs the row `row` of list `generation`, or, with no row, the first result for
        /// `query`, typed since the shown list was made.
        Run { generation: u64, row: Option<u64>, query: String, shift: bool, option: bool, command: bool },
        Close,
    }

    /// What a menu item, button or palette row asks a window to do. Targets are named by ID,
    /// never by their position in a list, which may change before the command runs.
    /// A control of a sheet's form, in order.
    enum SheetItem {
        /// A text field; `label` is what VoiceOver reads, and shown above it with `titled`;
        /// `secure` hides the text; `autofill` is what the system may fill in ("username",
        /// "password", or "" for nothing). A `multiline` field takes new lines with Return and
        /// leaves the sheet's Return to ⌘Return; a `required` one must not be blank to confirm.
        Field {
            label: String,
            text: String,
            placeholder: String,
            secure: bool,
            titled: bool,
            autofill: String,
            multiline: bool,
            required: bool,
        },
        /// A pop-up menu; `label` is what VoiceOver reads, and shown beside it with `titled`.
        /// `inline` puts it on the row of the item before. It is disabled unless `enabled_for`
        /// is met.
        Choice {
            label: String,
            options: Vec<String>,
            selected: u32,
            titled: bool,
            inline: bool,
            enabled_for: Option<SheetCondition>,
        },
        Toggle { title: String, on: bool },
        /// Radio buttons, showing the group numbered by the choice at item `follows` (the first
        /// group without one), with `note` below them.
        Radios {
            label: String,
            groups: Vec<SheetRadioGroup>,
            follows: Option<u32>,
            note: String,
        },
        /// A heading for the items after it.
        Heading { text: String },
        /// Text in a field's place, labeled like one.
        Text { label: String, text: String },
    }

    enum Command {
        /// Asks first while a program runs in it.
        CloseTerminal { terminal: u64 },
        ReopenClosedTerminal { closed: u64 },
        /// A closed tab of the window, by the ID it got when it closed.
        ReopenClosedTab { closed: u64 },
        /// A closed window, by the ID it got when it closed.
        ReopenClosedWindow { closed: u64 },
        RunRecipe { recipe: String },
        EditRecipe { recipe: String },
        DeleteRecipe { recipe: String },
        EditQuickPrompt { prompt: String },
        DeleteQuickPrompt { prompt: String },
        MoveQuickPrompt { prompt: String, up: bool },
        RegisterAgentClient { client: String },
        UnregisterAgentClient { client: String },
        ShowAgentClientContent { client: String },
        RevealAgentClientConfig { client: String },
        /// An approved external agent, by its key and the space it was approved for.
        RevokeAgentClient { client: String, space: String },
        ResetSiteZoom { host: String },
        NewTab,
        ShowRecipeSettings,
        /// Runs the action of the extension installed as `id` on the current tab.
        PerformExtensionAction { id: String },
        ToggleExtensionPinned { id: String },
        /// Grants extension `id` access to `host`, the active page's host when the item was made.
        AllowExtensionOnSite { id: String, host: String },
        // Spaces. `space: None` means the window's space, as from the menu bar.
        /// The New Space sheet, for the profile of `space`.
        NewSpace { space: Option<String> },
        SwitchToSpace { space: String },
        SelectAdjacentSpace { next: bool },
        NewTabInSpace { space: Option<String> },
        NewFolderInSpace { space: Option<String> },
        EditSpace { space: Option<String> },
        DeleteSpace { space: Option<String> },
        ShowWorkingFolder { space: Option<String> },
        MoveSpace { space: Option<String>, up: bool },
        /// Lists one space or all spaces of the profile of `space` in the sidebar.
        ToggleAllSpaces { space: Option<String> },
        EditProfile { space: Option<String> },
        DeleteProfile { space: Option<String> },
    }

    enum SettingsPane {
        General,
        Appearance,
        Tabs,
        Browsing,
        Terminal,
        Agent,
        Privacy,
        Extensions,
        SitePermissions,
    }

    enum TourImportStatus {
        Importing,
        Done { browser: String, summary: String },
        Failed { message: String, needs_permission: bool },
    }

    enum PermissionKind {
        Notifications,
        Camera,
        Microphone,
        Geolocation,
        AgentActions,
        Popups,
        InsecureHttp,
    }

    enum PermissionChoice {
        Ask,
        Allow,
        Deny,
    }

    enum ExtensionSource {
        Store,
        File,
        Safari,
    }

    enum ExtensionProfiles {
        /// The only profile.
        Single { enabled: bool },
        /// `enabled` names the profiles it is on in, when not all.
        Several { all: bool, enabled: Vec<String> },
    }

    /// Where the settings categories are.
    enum SettingsNav {
        /// A column beside the pane, where the sidebar is.
        Column { width: f64 },
        /// A menu in a bar above the pane, which has no room for the column beside it.
        Bar { height: f64 },
    }

    enum ConnectTargetKind {
        Space { label: String },
        /// Creates the Agents space (`space` is its name) on the first connection; the profile's
        /// name is set when there are several.
        CreateAgents { space: String, profile_name: Option<String> },
    }

    enum AgentClientState {
        /// Registered with this copy of Noctis.
        Registered,
        /// Registered with another copy.
        RegisteredElsewhere,
        NotRegistered,
    }

    enum QuickPromptTarget {
        Page,
        PageAndOther,
        SpaceTabs,
        None,
    }

    enum QuickPromptDelivery {
        Send,
        Insert,
    }

    enum RecipeSchedule {
        None,
        /// `minute` is minutes after midnight.
        Daily { minute: u32 },
        /// `weekday_name` in the UI language.
        Weekly { weekday_name: String, minute: u32 },
        Every { hours: u32 },
    }

    enum TerminalThemeChoice {
        System,
        Light,
        Dark,
    }

    enum TranslationEngineChoice {
        System,
        ClaudeCode,
        Agy,
    }

    enum ThemeChoice {
        System,
        Light,
        Dark,
    }

    enum LibraryKind {
        History,
        Bookmarks,
    }

    /// Which history the History window lists.
    enum HistoryPeriod {
        Today,
        Yesterday,
        LastWeek,
        All,
    }

    /// What the user did in the History or Bookmarks window.
    enum LibraryAction {
        Search { query: String },
        SetPeriod { period: HistoryPeriod },
        SetGroupedBySite { on: bool },
        /// The list shows its last rows: loads the next page of history after the `loaded` rows.
        LoadMore { loaded: u32 },
        Open { urls: Vec<String> },
        Delete { urls: Vec<String> },
        /// Asks, then deletes the history of `site`.
        DeleteSite { site: String },
        /// Asks, then deletes the history of the site `url` is on.
        DeleteSiteOfPage { url: String },
        Rename { url: String },
        ClearHistory,
        SaveColumns { columns: String },
    }

    /// Shortcuts are named by their index and URL, and the action is dropped if that place now
    /// holds another page; closed tabs by their ID.
    enum NewTabAction {
        Search { text: String },
        OpenShortcut { index: u32, url: String },
        AddShortcut,
        EditShortcut { index: u32, url: String },
        DeleteShortcut { index: u32, url: String },
        ReopenClosedTab { closed: u64 },
    }

    /// A row of the sidebar's list. Hidden rows (in a collapsed space, folder or group) are sent
    /// too, so opening them can animate.
    ///
    /// A space header: `initial` is the name's first character, shown in the compact sidebar
    /// with `mark` beside it; `collapsible` when clicking collapses it (one of several spaces the
    /// all-spaces view lists); `current` names the current space of the all-spaces view in
    /// brighter text; `dot` is the terminal dot beside the name; `gap` is the space above it;
    /// `profile` is the profile it belongs to, among whose spaces a collapsible header can be
    /// dragged.
    /// A group's `icon` is its first tab's favicon key. A tab's `split` is 1 for the left tab of
    /// a Split View pair, 2 for the right one, else 0; `folder` is the folder it is listed in, or
    /// empty. A New Tab row's `space` is empty for a
    /// private window's top row.
    enum SidebarRow {
        Space {
            space: String,
            name: String,
            initial: String,
            collapsible: bool,
            collapsed: bool,
            current: bool,
            dot: SidebarDot,
            mark: SidebarDot,
            hidden: bool,
            gap: f64,
            profile: String,
        },
        Folder { space: String, folder: String, name: String, collapsed: bool, hidden: bool },
        Group {
            space: String,
            host: String,
            name: String,
            count: u32,
            icon: u64,
            collapsed: bool,
            hidden: bool,
        },
        Tab { id: u64, hidden: bool, split: u32, folder: String },
        NewTab { space: String, name: String, hidden: bool },
    }

    /// What Rust sends the sidebar's list after it is made.
    /// The slides: while a space swipe follows the fingers, the lists of the spaces before and
    /// after the current one are drawn `width` to its left and right and move with it, `offset`
    /// to the right of its place. When the fingers lift the list goes from `from` to `to`; with
    /// `old` (the list before) the space switched, so `old` moves from `from` to `to` while the
    /// new list comes in from where its image was. A short slide, when the space changes from a
    /// dot, a menu or the keyboard, moves `old` by `distance` toward `sign` as it fades out, while
    /// the new list fades in from the other side. `previous_top` and `next_top` are where the
    /// lists beside were last scrolled to, and `top` where the list was scrolled to before the
    /// space switched, each from its top, so each list shows as it will be.
    enum SidebarUpdate {
        Full { snapshot: SidebarSnapshot },
        Tabs { change: SidebarTabsChange },
        SlideBegin {
            previous: Option<SidebarSnapshot>,
            next: Option<SidebarSnapshot>,
            width: f64,
            previous_top: f64,
            next_top: f64,
        },
        SlideMove { offset: f64 },
        SlideSettle { from: f64, to: f64, old: Option<SidebarSnapshot>, top: f64, duration: f64 },
        SlideShort { old: SidebarSnapshot, top: f64, sign: f64, distance: f64, duration: f64 },
        SlideEnd,
        /// Scrolls `space`'s header into view.
        RevealSpace { space: String },
        /// Scrolls the folder's header into view and turns its name into a field.
        EditFolderName { space: String, folder: String },
    }

    enum SidebarDot {
        None,
        Busy,
        Attention,
        Unread,
    }

    /// What a right-click or VoiceOver's Show Menu was on.
    enum SidebarTarget {
        Tab { id: u64 },
        Space { space: String },
        Folder { space: String, folder: String },
        Group { space: String, host: String },
        NewTab { space: String },
        /// Empty space in the list.
        List,
    }

    enum SidebarAction {
        /// Pressed (on mouse down) or chosen with VoiceOver.
        SelectTab { id: u64 },
        CloseTab { id: u64 },
        UnpinTab { id: u64 },
        ToggleMute { id: u64 },
        ToggleSpace { space: String },
        ToggleFolder { space: String, folder: String },
        ToggleGroup { space: String, host: String },
        NewTab { space: String },
        /// Opens the menu of `target` at `x`, `y` in the list (top-left origin).
        Menu { target: SidebarTarget, x: f64, y: f64 },
        /// Moves the dragged tab to `target` while the drag goes on.
        MoveTab { id: u64, target: SidebarDrop },
        /// The dragged tab is outside the list, at `x`, `y` in the window (bottom-left origin):
        /// over a page edge it can form a Split View with the tab shown before the drag.
        DragTabOutside { id: u64, x: f64, y: f64 },
        DropTab { id: u64, onto: TabDrop },
        /// Moves `space` to `position` among its profile's spaces, if they are still `order`.
        MoveSpace { space: String, position: u32, order: Vec<String> },
        /// A drag of tab `id` began; `previous` (0 for none) is the tab shown when it was pressed.
        BeginTabDrag { id: u64, previous: u64 },
        /// The drag of tab `id` ended without a drop: the tab or the list went away.
        CancelTabDrag { id: u64 },
        /// The user gave the drag up: the tabs go back to how they were when it began.
        RevertTabDrag { id: u64 },
        RenameFolder { space: String, folder: String, name: String },
    }

    /// Where a tab drag ended.
    enum TabDrop {
        /// Where the drag has already moved it.
        InPlace,
        /// On tab `tab`'s Split View button.
        SplitView { tab: u64 },
        /// Resting on tab `tab`'s row: into its folder, or a new one with it.
        Folder { tab: u64 },
        /// Outside the list, at `x`, `y` in the window (bottom-left origin).
        Outside { x: f64, y: f64 },
    }

    /// Where a dragged tab moves: before or after another tab's row (whichever side it came from),
    /// to the top of a folder, or to the end of its space.
    enum SidebarDrop {
        Row { id: u64 },
        Folder { folder: String },
        End,
    }

    /// What a right-click on the row was on: a dot (by its `key`, a profile's with `profile`), the
    /// profile line, or the rest (with New Space).
    enum StripTarget {
        Dot { key: String, profile: bool },
        Profile,
        Empty,
    }

    enum SpaceStripAction {
        /// The dot with `key` (a profile's with `profile`) was clicked.
        Press { key: String, profile: bool },
        /// Opens the menu of `target` at `x`, `y` in the row's view (top-left origin).
        Menu { target: StripTarget, x: f64, y: f64 },
        NewSpace,
        /// Moves `space` to `position` among its profile's spaces, if they are still `order`.
        MoveSpace { space: String, position: u32, order: Vec<String> },
    }

    enum AddressTint {
        Secondary,
        Text,
        Accent,
        Yellow,
        Warning,
    }

    enum PrivateNewTabAction {
        Press,
        /// Opens the row's menu at `x`, `y` in its view (top-left origin).
        Menu { x: f64, y: f64 },
    }

    enum ToolbarAction {
        /// The button `id` at `x`, `width` in its view (top-left origin) was clicked.
        Press { id: String, x: f64, width: f64 },
    }

    enum ResponsiveAction {
        Device { index: u32 },
        /// The text of both size fields.
        Size { width: String, height: String },
        Rotate,
        Scale { index: u32 },
        Mobile,
        Done,
    }

    /// What the user did in a Swift screen.
    enum Action {
        SelectSettingsPane { pane: SettingsPane },
        CloseSettings,
        SetTheme { theme: ThemeChoice },
        SetTabSleep { minutes: u64 },
        SetSiteStacks { on: bool },
        ClearNeverStacked,
        SetNewTabOpensAgent { on: bool },
        SetSearchEngine { key: String },
        SetSearchSuggestions { on: bool },
        ChooseDownloadFolder,
        SetAskWhereToSave { on: bool },
        SetTranslationEngine { engine: TranslationEngineChoice },
        SetTranslationModel { id: String },
        SetDefaultZoom { zoom: f64 },
        SetAutoPictureInPicture { on: bool },
        SetTerminalEnabled { on: bool },
        SetTerminalTheme { theme: TerminalThemeChoice },
        SetTerminalThemeName { name: String },
        SetTerminalFont { family: String },
        SetTerminalFontSize { points: u32 },
        SetTerminalScrollback { megabytes: u32 },
        SetTerminalOptionAsMeta { on: bool },
        SetTerminalNotify { on: bool },
        SetTerminalRestoreContent { on: bool },
        SetTerminalPreventSleep { on: bool },
        SetContentBlocking { on: bool },
        SetCookieConsent { on: bool },
        SetHttpsOnly { on: bool },
        BlockSiteAgain { profile: String, domain: String },
        UpdateFilterLists,
        ClearBrowsingData,
        SetAgentConfirmsRiskyOnly { on: bool },
        SetAgentConnections { on: bool },
        SetAgentDefaultSpace { space: String },
        AddQuickPrompt,
        AddRecipe,
        TourContinue,
        TourBack,
        TourEnd,
        /// Imports from source `source` into profile `profile` (indices into the snapshot).
        TourImport { source: u32, profile: u32 },
        TourOpenFullDiskAccess,
        TourRegisterClient { client: String },
        SetPermissionDefault { permission: PermissionKind, deny: bool },
        ShowPermissionsOfSpace { space: String },
        /// Changes one decision of `origin` in `space` (agent actions) or its profile.
        SetSitePermission { space: String, origin: String, permission: PermissionKind, choice: PermissionChoice },
        /// Removes every record of `origin` in `space` and its profile.
        ForgetSitePermissions { space: String, origin: String },
        AddExtensionFromStore,
        AddExtensionFromFile,
        AddSafariExtension { path: String },
        RemoveExtension { id: String },
        ReviewExtensionUpdate { id: String },
        SetExtensionEnabled { id: String, on: bool },
        ChooseExtensionProfiles { id: String },
        SetExtensionPrivate { id: String, on: bool },
        SetExtensionPinned { id: String, on: bool },
        SetExtensionSiteAccess { id: String, limited: bool },
        RemoveExtensionSite { id: String, host: String },
        OpenExtensionOptions { id: String },
        MakeDefaultBrowser,
        SetLanguage { code: Option<String> },
        Restart,
        SetCloseWindowShortcut { on: bool },
        ShowTour,
        /// An action of the History or Bookmarks window.
        Library { action: LibraryAction },
        /// An action of a new tab page.
        NewTab { action: NewTabAction },
        /// An action of the find bar.
        FindBar { action: FindBarAction },
        /// An action of the downloads popover.
        Downloads { action: DownloadsAction },
        /// An action of the agent column.
        Chat { action: ChatAction },
        /// An action of the page's confirmation bar.
        Approval { action: ApprovalAction },
        /// An action of the link preview's header.
        Peek { action: PeekAction },
        /// An action of the explanation popover.
        Explain { action: ExplainAction },
        /// An action of the terminal strip.
        TerminalStrip { action: TerminalStripAction },
        /// An action of the command palette.
        Palette { action: PaletteAction },
        /// An action of a window's sidebar.
        Sidebar { action: SidebarAction },
        Run { command: Command },
        /// The answer to a request: the chosen button, and a value for each item of its form
        /// (a field's text, a choice's index, "1" or "0" for a checkbox, "" for a heading).
        Answer { request: u64, choice: u32, values: Vec<String> },
        /// The user changed item `edited` of a checked form, which now holds `values`.
        SheetChanged { request: u64, values: Vec<String>, edited: u32 },
        /// Measures a round trip; does nothing.
        Ping { sequence: u64 },
        /// An action of a window's row of space dots.
        SpaceStrip { action: SpaceStripAction },
        /// A toolbar or address bar button was clicked.
        Toolbar { action: ToolbarAction },
        /// The address bar suggestion at `index` was clicked.
        OpenSuggestion { index: u32 },
        /// An action of a private window's New Tab row.
        PrivateNewTab { action: PrivateNewTabAction },
        /// An action of the responsive design bar drawn for tab `tab`.
        Responsive { tab: u64, action: ResponsiveAction },
    }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camel_matches_serde() {
        assert_eq!(camel("is_default_browser"), "isDefaultBrowser");
        assert_eq!(camel("MakeDefaultBrowser"), "makeDefaultBrowser");
        assert_eq!(camel("on"), "on");
    }

    #[test]
    fn actions_are_tagged_like_the_swift_coder() {
        let json = serde_json::to_string(&Action::SetLanguage { code: None }).unwrap();
        assert_eq!(json, r#"{"type":"setLanguage","code":null}"#);
        let parsed: Action = serde_json::from_str(r#"{"type":"setLanguage"}"#).unwrap();
        assert_eq!(parsed, Action::SetLanguage { code: None });
        let parsed: Action =
            serde_json::from_str(r#"{"type":"setCloseWindowShortcut","on":true}"#).unwrap();
        assert_eq!(parsed, Action::SetCloseWindowShortcut { on: true });
    }

    /// Writes the Swift declarations, as ts-rs exports the TypeScript ones; the next build
    /// compiles them.
    #[test]
    fn export_swift_contract() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("swift/UI/Generated/Contract.swift");
        let source = swift_source();
        if std::fs::read_to_string(&path).ok().as_deref() != Some(source.as_str()) {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, source).unwrap();
        }
    }
}
