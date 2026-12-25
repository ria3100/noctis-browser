// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The Extensions pane of the settings window: a menu of install sources (Chrome Web Store, file,
//! Safari extensions) followed by one card per installed extension with its spaces, private
//! windows, site access, toolbar pinning, options, and removal.
//!
//! Per-extension controls encode their target in the identifier as `kind:extension id[:detail]`.

use std::path::PathBuf;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{MainThreadOnly, Message, sel};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSButton, NSMenu, NSModalResponse, NSModalResponseOK,
    NSOpenPanel, NSPopUpButton, NSStackView, NSSwitch, NSTextField,
    NSUserInterfaceItemIdentification, NSView,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

use super::WindowController;
use super::settings_window::{Row, Section};
use crate::cocoa::TargetAction;
use crate::extensions::{self, Installed, Source, install};
use crate::space::DataScope;
use crate::ui::button::Kind as ButtonKind;

/// Size of the icon next to an extension's name.
const ICON_SIZE: f64 = 16.0;
/// Most characters shown of an extension's name, of its version and of one site pattern or
/// permission name, which its manifest sets.
const MANIFEST_NAME_MAX_CHARS: usize = 60;
const MANIFEST_VERSION_MAX_CHARS: usize = 30;
const MANIFEST_ITEM_MAX_CHARS: usize = 100;

/// Width of the Chrome Web Store URL field.
const STORE_FIELD_WIDTH: f64 = 320.0;

const STORE_FIELD_HEIGHT: f64 = 24.0;

/// Identifier kinds for per-extension switches and buttons.
const KIND_SPACE: &str = "space";
const KIND_PRIVATE: &str = "private";
const KIND_PINNED: &str = "pinned";
/// On or off in the only profile.
const KIND_ENABLED: &str = "enabled";
const KIND_OPTIONS: &str = "options";
const KIND_REMOVE: &str = "remove";
const KIND_UPDATE: &str = "update";
const KIND_ACCESS: &str = "access";
/// Followed by `<id>:<host>`.
const KIND_SITE: &str = "site";

impl WindowController {
    pub(super) fn extension_sections(&self) -> Vec<Section> {
        let mut sections = vec![Section::new("add", None, self.extension_add_rows())];
        for entry in extensions::installed() {
            sections.push(self.extension_section(&entry));
        }
        sections
    }

    /// One pull-down for every install source.
    fn extension_add_rows(&self) -> Vec<Row> {
        vec![Row {
            title: tr!("extensions-add-title-row"),
            description: None,
            help: Some(tr!("extensions-add-description")),
            reveal: false,
            control: self.extension_add_menu(),
        }]
    }

    /// "Add" with Chrome Web Store…, File… and a submenu of the Safari extensions found (item
    /// tags are indices into them).
    fn extension_add_menu(&self) -> Retained<NSView> {
        let mtm = self.mtm();
        let popup = NSPopUpButton::initWithFrame_pullsDown(
            NSPopUpButton::alloc(mtm),
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0)),
            true,
        );
        popup.setAutoenablesItems(false);
        // In a pull-down menu the first item is the button title.
        popup.addItemWithTitle(&NSString::from_str(&tr!("extensions-add-menu")));
        for (title, action) in [
            (
                tr!("extensions-add-from-store"),
                sel!(addExtensionFromStore:),
            ),
            (tr!("extensions-add-from-file"), sel!(addExtensionFromFile:)),
        ] {
            popup.addItemWithTitle(&NSString::from_str(&title));
            if let Some(item) = popup.lastItem() {
                item.set_target_action(self, action);
            }
        }
        popup.addItemWithTitle(&NSString::from_str(&tr!("extensions-add-safari")));
        if let Some(item) = popup.lastItem() {
            let submenu = NSMenu::new(mtm);
            submenu.setAutoenablesItems(false);
            let found = install::safari_extensions();
            if found.is_empty() {
                let none = crate::cocoa::menu_item(mtm, &tr!("extensions-safari-none"), None, "");
                none.setEnabled(false);
                submenu.addItem(&none);
            }
            for (index, (name, _)) in found.iter().enumerate() {
                let entry = crate::cocoa::menu_item(mtm, name, None, "");
                entry.set_target_action(self, sel!(addSafariExtension:));
                entry.setTag(isize::try_from(index).unwrap_or(0));
                submenu.addItem(&entry);
            }
            item.setSubmenu(Some(&submenu));
        }
        Retained::into_super(Retained::into_super(Retained::into_super(popup)))
    }

    fn extension_section(&self, entry: &Installed) -> Section {
        let extension = extensions::extension(&entry.id);
        let mut section = Section::new(&entry.id, Some(extension_heading(entry)), Vec::new());
        // SAFETY: Reads properties of a loaded extension.
        section.description = extension
            .as_ref()
            .and_then(|e| unsafe { e.displayDescription() })
            .map(|d| d.to_string());
        section.icon = extension.as_ref().and_then(|e| {
            // SAFETY: Reads properties of a loaded extension.
            unsafe { e.iconForSize(NSSize::new(ICON_SIZE, ICON_SIZE)) }
        });
        section.rows = self.extension_rows(entry);
        section
    }

    fn extension_rows(&self, entry: &Installed) -> Vec<Row> {
        let extension = extensions::extension(&entry.id);
        let mut info = vec![source_text(&entry.source)];
        if let Some(error) = extensions::failure(&entry.id) {
            info.push(tr!("extensions-load-failed", error = error));
        }
        if let Some(extension) = &extension {
            let unsupported = extensions::unsupported_permissions(extension);
            if !unsupported.is_empty() {
                info.push(tr!(
                    "extensions-unsupported-permissions",
                    permissions = join_list(&manifest_items(&unsupported))
                ));
            }
        }
        let mut rows = vec![Row {
            title: tr!("extensions-source"),
            description: Some(info.join("\n")),
            help: None,
            reveal: false,
            control: self.extension_button(&tr!("extensions-remove"), KIND_REMOVE, &entry.id),
        }];
        if let Some((version, sites, permissions, _)) = extensions::held_update(&entry.id) {
            rows.push(Row {
                title: tr!("extensions-update-available", version = version),
                description: Some(access_lines(&sites, &permissions).join("\n")),
                help: None,
                reveal: false,
                control: self.extension_button(
                    &tr!("extensions-update-review"),
                    KIND_UPDATE,
                    &entry.id,
                ),
            });
        }
        rows.push(self.extension_spaces_row(entry));
        rows.push(Row {
            title: tr!("extensions-private"),
            description: Some(tr!("extensions-private-description")),
            help: None,
            reveal: false,
            control: self.extension_switch(entry.private, &format!("{KIND_PRIVATE}:{}", entry.id)),
        });
        rows.extend(self.site_access_rows(entry));
        rows.push(Row {
            title: tr!("extensions-pin"),
            description: None,
            help: Some(tr!("extensions-pin-description")),
            reveal: false,
            control: self.extension_switch(entry.pinned, &format!("{KIND_PINNED}:{}", entry.id)),
        });
        if extension
            .as_ref()
            // SAFETY: Reads properties of a loaded extension.
            .is_some_and(|e| unsafe { e.hasOptionsPage() })
        {
            rows.push(Row {
                title: tr!("extensions-options"),
                description: None,
                help: Some(tr!("extensions-options-description")),
                reveal: false,
                control: self.extension_button(
                    &tr!("extensions-options-open"),
                    KIND_OPTIONS,
                    &entry.id,
                ),
            });
        }
        rows
    }

    /// On or off while there is one profile; with several, all profiles or the chosen ones
    /// (listed in the description).
    fn extension_spaces_row(&self, entry: &Installed) -> Row {
        let profiles = crate::space::profiles();
        if let [only] = profiles.as_slice() {
            let on = entry.is_enabled(&DataScope::Profile(only.clone()));
            return Row {
                title: tr!("extensions-enabled"),
                description: None,
                help: None,
                reveal: false,
                control: self.extension_switch(on, &format!("{KIND_ENABLED}:{}", entry.id)),
            };
        }
        let enabled: Vec<String> = profiles
            .iter()
            .filter(|profile| entry.is_enabled(&DataScope::Profile((*profile).clone())))
            .map(crate::space::profile_name)
            .collect();
        let all = profiles
            .iter()
            .all(|profile| entry.is_enabled(&DataScope::Profile(profile.clone())));
        let titles = [
            tr!("extensions-profiles-all"),
            tr!("extensions-profiles-chosen"),
        ];
        let items: Vec<(&str, isize)> = titles.iter().map(|t| (t.as_str(), 0)).collect();
        let popup = self.settings_popup(&items, usize::from(!all), sel!(extensionSpacesChanged:));
        popup.setIdentifier(Some(&NSString::from_str(&format!(
            "{KIND_SPACE}:{}",
            entry.id
        ))));
        let description = if all {
            None
        } else if enabled.is_empty() {
            Some(tr!("extensions-profiles-none"))
        } else {
            Some(enabled.join(&tr!("extensions-list-separator")))
        };
        Row {
            title: tr!("extensions-profiles"),
            description,
            help: None,
            reveal: false,
            control: popup,
        }
    }

    /// "All Profiles" enables it everywhere; "Chosen Profiles…" asks which.
    pub(crate) fn extension_spaces_changed(&self, sender: &NSPopUpButton) {
        let identifier = sender.identifier().map_or_default(|i| i.to_string());
        let Some((KIND_SPACE, id)) = identifier.split_once(':') else {
            return;
        };
        if sender.indexOfSelectedItem() == 0 {
            set_enabled_everywhere(id, true);
        } else {
            self.choose_extension_spaces(id);
        }
    }

    /// A sheet with a checkbox per profile.
    pub(crate) fn choose_extension_spaces(&self, id: &str) {
        let Some(entry) = extensions::installed().into_iter().find(|e| e.id == id) else {
            return;
        };
        let mtm = self.mtm();
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(&tr!(
            "extensions-profiles-title",
            name = extension_name(&entry)
        )));
        alert.addButtonWithTitle(&NSString::from_str(&tr!("extensions-spaces-apply")));
        crate::ui::add_cancel_button(&alert, &tr!("extensions-cancel"));
        let profiles = crate::space::profiles();
        let list = NSStackView::new(mtm);
        list.setOrientation(objc2_app_kit::NSUserInterfaceLayoutOrientation::Vertical);
        list.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
        let boxes: Vec<(DataScope, Retained<NSButton>)> = profiles
            .into_iter()
            .map(|profile| {
                // SAFETY: A checkbox without a target or action.
                let check = unsafe {
                    NSButton::checkboxWithTitle_target_action(
                        &NSString::from_str(&crate::space::profile_name(&profile)),
                        None,
                        None,
                        mtm,
                    )
                };
                let scope = DataScope::Profile(profile);
                check.setState(if entry.is_enabled(&scope) {
                    objc2_app_kit::NSControlStateValueOn
                } else {
                    objc2_app_kit::NSControlStateValueOff
                });
                list.addArrangedSubview(&check);
                (scope, check)
            })
            .collect();
        list.setFrameSize(list.fittingSize());
        alert.setAccessoryView(Some(&list));
        let id = id.to_owned();
        let this = self.retain();
        self.present_alert_sheet(&alert, move |response| {
            if response == NSAlertFirstButtonReturn {
                for (scope, check) in &boxes {
                    let on = check.state() == objc2_app_kit::NSControlStateValueOn;
                    extensions::set_enabled(&id, scope, on);
                }
            }
            this.refresh_extension_settings();
        });
    }

    /// Site access choice, then the allowed sites with Remove when limited.
    fn site_access_rows(&self, entry: &Installed) -> Vec<Row> {
        let titles = [
            tr!("extensions-site-access-all"),
            tr!("extensions-site-access-allowed"),
        ];
        let items: Vec<(&str, isize)> = titles.iter().map(|t| (t.as_str(), 0)).collect();
        let popup = self.settings_popup(
            &items,
            usize::from(entry.allowed_sites.is_some()),
            sel!(extensionSiteAccessChanged:),
        );
        popup.setIdentifier(Some(&NSString::from_str(&format!(
            "{KIND_ACCESS}:{}",
            entry.id
        ))));
        let mut rows = vec![Row {
            title: tr!("extensions-site-access"),
            description: Some(if entry.allowed_sites.is_some() {
                tr!("extensions-site-access-allowed-note")
            } else {
                tr!("extensions-site-access-all-description")
            }),
            help: entry
                .allowed_sites
                .is_some()
                .then(|| tr!("extensions-site-access-allowed-description")),
            reveal: false,
            control: popup,
        }];
        for host in entry.allowed_sites.iter().flatten() {
            rows.push(Row {
                title: host.clone(),
                description: None,
                help: None,
                reveal: true,
                control: self.extension_button(
                    &tr!("extensions-site-remove"),
                    KIND_SITE,
                    &format!("{}:{host}", entry.id),
                ),
            });
        }
        rows
    }

    pub(crate) fn extension_site_access_changed(sender: &objc2_app_kit::NSPopUpButton) {
        let identifier = sender.identifier().map_or_default(|i| i.to_string());
        if let Some((KIND_ACCESS, id)) = identifier.split_once(':') {
            set_site_access(id, sender.indexOfSelectedItem() == 1);
        }
    }

    fn extension_switch(&self, on: bool, identifier: &str) -> Retained<NSView> {
        let view = self.settings_switch(on, sel!(extensionSwitchChanged:));
        view.setIdentifier(Some(&NSString::from_str(identifier)));
        view
    }

    fn extension_button(&self, title: &str, kind: &str, id: &str) -> Retained<NSView> {
        let look = if kind == KIND_REMOVE {
            ButtonKind::Destructive
        } else {
            ButtonKind::Normal
        };
        let view = self.settings_button_of(look, title, sel!(extensionButtonPressed:));
        view.setIdentifier(Some(&NSString::from_str(&format!("{kind}:{id}"))));
        view
    }

    pub(crate) fn extension_switch_changed(sender: &NSSwitch) {
        let on = sender.state() == objc2_app_kit::NSControlStateValueOn;
        let identifier = sender.identifier().map_or_default(|i| i.to_string());
        let parts: Vec<&str> = identifier.splitn(3, ':').collect();
        match parts.as_slice() {
            [KIND_PRIVATE, id] => extensions::set_enabled(id, &DataScope::Private, on),
            [KIND_PINNED, id] => extensions::set_pinned(id, on),
            [KIND_ENABLED, id] => set_enabled_everywhere(id, on),
            _ => {}
        }
    }

    pub(crate) fn extension_button_pressed(&self, sender: &NSButton) {
        let identifier = sender.identifier().map_or_default(|i| i.to_string());
        match identifier.split_once(':') {
            Some((KIND_REMOVE, id)) => self.confirm_remove_extension(id),
            Some((KIND_OPTIONS, id)) => self.open_extension_options(id),
            Some((KIND_UPDATE, id)) => self.confirm_update(id),
            Some((KIND_SITE, rest)) => {
                if let Some((id, host)) = rest.split_once(':') {
                    remove_allowed_site(id, host);
                }
            }
            _ => {}
        }
    }

    fn show_settings_message(&self, title: &str, message: &str) {
        self.notify(title, message);
    }

    pub(crate) fn confirm_remove_extension(&self, id: &str) {
        let name = extensions::installed()
            .iter()
            .find(|e| e.id == id)
            .map_or_default(extension_heading);
        let id = id.to_owned();
        let mtm = self.mtm();
        self.confirm(&remove_confirmation(&name), move |reply| {
            if reply.confirmed {
                extensions::remove(mtm, &id);
            }
        });
    }

    /// Asks whether to install an update that needs more access.
    pub(crate) fn confirm_update(&self, id: &str) {
        let Some((version, sites, permissions, in_place)) = extensions::held_update(id) else {
            return;
        };
        // SAFETY: Reads properties of a loaded extension.
        let name = extensions::extension(id)
            .and_then(|e| unsafe { e.displayName() })
            .map_or_else(|| tr!("extensions-unnamed"), |n| n.to_string());
        let confirmation = update_confirmation(&name, &version, &sites, &permissions, in_place);
        let id = id.to_owned();
        let mtm = self.mtm();
        self.confirm(&confirmation, move |reply| {
            if reply.confirmed {
                extensions::accept_update(mtm, &id);
            } else if reply.alternate {
                extensions::decline_update(&id);
            }
        });
    }

    /// Opens the extension's options page in a tab of the front window's current space.
    pub(crate) fn open_extension_options(&self, id: &str) {
        let Some(front) = super::front_controller() else {
            return;
        };
        let scope = front.current_scope();
        let url = crate::space::data_scope(&scope)
            .map_or_default(|data| extensions::contexts(&data))
            .into_iter()
            .find(|(entry, _)| entry.id == id)
            // SAFETY: Reads properties of a loaded extension context.
            .and_then(|(_, context)| unsafe { context.optionsPageURL() })
            .and_then(|u| u.absoluteString())
            .and_then(|s| url::Url::parse(&s.to_string()).ok());
        let Some(url) = url else {
            self.show_settings_message(
                &tr!("extensions-options-unavailable"),
                &tr!("extensions-options-unavailable-message"),
            );
            return;
        };
        front.add_tab(scope, Some(&url));
        if let Some(window) = front.window() {
            window.makeKeyAndOrderFront(None);
        }
    }

    pub(crate) fn add_extension_from_store(&self) {
        let mtm = self.mtm();
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(&tr!("extensions-store-title")));
        alert.setInformativeText(&NSString::from_str(&tr!("extensions-store-message")));
        alert.addButtonWithTitle(&NSString::from_str(&tr!("extensions-add-confirm")));
        crate::ui::add_cancel_button(&alert, &tr!("extensions-cancel"));
        let field = NSTextField::initWithFrame(
            NSTextField::alloc(mtm),
            NSRect::new(
                NSPoint::new(0.0, 0.0),
                NSSize::new(STORE_FIELD_WIDTH, STORE_FIELD_HEIGHT),
            ),
        );
        field.setPlaceholderString(Some(&NSString::from_str(
            "https://chromewebstore.google.com/detail/…",
        )));
        alert.setAccessoryView(Some(&field));
        alert.layout();
        alert.window().setInitialFirstResponder(Some(&field));
        let this = self.retain();
        self.present_alert_sheet(&alert, move |response| {
            if response != NSAlertFirstButtonReturn {
                return;
            }
            let input = field.stringValue().to_string();
            let this_for_done = this.clone();
            install::from_store(mtm, &input, move |result| {
                this_for_done.confirm_install(result);
            });
        });
    }

    pub(crate) fn add_extension_from_file(&self) {
        let Some(window) = self.settings_window() else {
            return;
        };
        let panel = NSOpenPanel::openPanel(self.mtm());
        panel.setCanChooseFiles(true);
        panel.setCanChooseDirectories(true);
        panel.setAllowsMultipleSelection(false);
        panel.setMessage(Some(&NSString::from_str(&tr!("extensions-file-message"))));
        let this = self.retain();
        let panel_for_handler = panel.clone();
        let handler = RcBlock::new(move |response: NSModalResponse| {
            if response != NSModalResponseOK {
                return;
            }
            let Some(path) = panel_for_handler
                .URL()
                .and_then(|u| u.path())
                .map(|p| PathBuf::from(p.to_string()))
            else {
                return;
            };
            let this_for_done = this.clone();
            install::from_file(this.mtm(), &path, move |result| {
                this_for_done.confirm_install(result);
            });
        });
        panel.beginSheetModalForWindow_completionHandler(&window, &handler);
    }

    pub(crate) fn add_safari_extension(&self, index: isize) {
        let found = install::safari_extensions();
        let Some((_, path)) = usize::try_from(index).ok().and_then(|i| found.get(i)) else {
            return;
        };
        let this = self.retain();
        install::from_safari(self.mtm(), path, move |result| this.confirm_install(result));
    }

    /// Installs the Safari extension at `path` if it is still among those found.
    pub(crate) fn add_safari_extension_at(&self, path: &std::path::Path) {
        if let Some((_, path)) = install::safari_extensions()
            .into_iter()
            .find(|(_, found)| found == path)
        {
            let this = self.retain();
            install::from_safari(self.mtm(), &path, move |result| {
                this.confirm_install(result);
            });
        }
    }

    /// Shows the loaded extension's name and permissions and asks whether to install it.
    pub(super) fn confirm_install(&self, result: Result<install::Pending, String>) {
        let pending = match result {
            Ok(pending) => pending,
            Err(message) => {
                self.show_settings_message(&tr!("extensions-add-failed"), &message);
                return;
            }
        };
        let extension = &pending.extension;
        // SAFETY: Reads properties of a loaded extension.
        let (name, version) = unsafe {
            (
                extension
                    .displayName()
                    .map_or_else(|| tr!("extensions-unnamed"), |n| n.to_string()),
                extension
                    .displayVersion()
                    .map_or_else(String::new, |v| v.to_string()),
            )
        };
        let name = crate::ui::untrusted_line(&name, MANIFEST_NAME_MAX_CHARS);
        let version = crate::ui::untrusted_line(&version, MANIFEST_VERSION_MAX_CHARS);
        let extensions::Access {
            permissions,
            sites: patterns,
        } = extensions::requested_access(extension);
        let unsupported = manifest_items(&extensions::unsupported_permissions(extension));
        let mut confirmation =
            install_confirmation(&name, &version, &patterns, &permissions, &unsupported);
        // SAFETY: Reads the loaded extension's icon to use as the sheet icon.
        if let Some(icon) = unsafe { extension.iconForSize(NSSize::new(64.0, 64.0)) } {
            confirmation = confirmation.icon(icon);
        }
        let this = self.retain();
        self.confirm(&confirmation, move |reply| {
            if !reply.confirmed {
                pending.discard();
                return;
            }
            if let Err(message) = install::commit(pending) {
                this.show_settings_message(&tr!("extensions-add-failed"), &message);
            }
        });
    }
}

/// Turns extension `id` on or off in every profile.
pub(crate) fn set_enabled_everywhere(id: &str, on: bool) {
    for profile in crate::space::profiles() {
        extensions::set_enabled(id, &DataScope::Profile(profile), on);
    }
}

/// Lets extension `id` reach every site it requests, or only the allowed ones.
pub(crate) fn set_site_access(id: &str, limited: bool) {
    let current = allowed_sites(id);
    if let Some(change) = site_access_change(limited, current) {
        extensions::set_allowed_sites(id, change);
    }
}

/// Takes `host` off extension `id`'s allowed sites.
pub(crate) fn remove_allowed_site(id: &str, host: &str) {
    if let Some(hosts) = without_site(allowed_sites(id), host) {
        extensions::set_allowed_sites(id, Some(hosts));
    }
}

fn allowed_sites(id: &str) -> Option<Vec<String>> {
    extensions::installed()
        .into_iter()
        .find(|e| e.id == id)
        .and_then(|e| e.allowed_sites)
}

/// The allowed sites after choosing every site (`None`) or only allowed ones, which starts from
/// those already allowed; None when nothing changes.
#[expect(
    clippy::option_option,
    reason = "None is no change; the inner None is every site, as `set_allowed_sites` takes it"
)]
fn site_access_change(limited: bool, current: Option<Vec<String>>) -> Option<Option<Vec<String>>> {
    (limited != current.is_some()).then(|| limited.then(|| current.unwrap_or_default()))
}

/// The allowed sites without `host`; None when the extension reaches every site, which removing
/// one site must not turn into a list.
fn without_site(current: Option<Vec<String>>, host: &str) -> Option<Vec<String>> {
    current.map(|hosts| hosts.into_iter().filter(|h| h != host).collect())
}

/// The pane's values for the Swift screen.
pub(crate) fn swift_snapshot() -> crate::swift_ui::contract::ExtensionsSnapshot {
    use crate::swift_ui::contract::{ExtensionsSnapshot, SafariExtension};
    ExtensionsSnapshot {
        extensions: extensions::installed().iter().map(swift_row).collect(),
        safari: install::safari_extensions()
            .into_iter()
            .map(|(name, path)| SafariExtension {
                name,
                path: path.to_string_lossy().into_owned(),
            })
            .collect(),
    }
}

fn swift_row(entry: &Installed) -> crate::swift_ui::contract::ExtensionRow {
    use crate::swift_ui::contract::{
        ExtensionProfiles, ExtensionRow, ExtensionSource, HeldExtensionUpdate,
    };
    let extension = extensions::extension(&entry.id);
    let profiles = crate::space::profiles();
    let enabled_in =
        |profile: &crate::space::ProfileId| entry.is_enabled(&DataScope::Profile(profile.clone()));
    ExtensionRow {
        id: entry.id.clone(),
        name: extension
            .as_ref()
            // SAFETY: Reads properties of a loaded extension.
            .and_then(|e| unsafe { e.displayName() })
            .map(|n| n.to_string()),
        version: entry.version.clone(),
        description: extension
            .as_ref()
            // SAFETY: Reads properties of a loaded extension.
            .and_then(|e| unsafe { e.displayDescription() })
            .map(|d| d.to_string()),
        icon_png: extension
            .as_ref()
            // SAFETY: Reads properties of a loaded extension.
            .and_then(|e| unsafe { e.iconForSize(NSSize::new(ICON_SIZE, ICON_SIZE)) })
            .and_then(|icon| crate::cocoa::png_data(&icon, ICON_SIZE * 2.0))
            .map(|png| crate::swift_ui::base64(&png)),
        source: match entry.source {
            Source::Store(_) => ExtensionSource::Store,
            Source::File => ExtensionSource::File,
            Source::Safari => ExtensionSource::Safari,
        },
        load_error: extensions::failure(&entry.id),
        unsupported: extension.as_ref().map_or_else(Vec::new, |e| {
            manifest_items(&extensions::unsupported_permissions(e))
        }),
        held_update: extensions::held_update(&entry.id).map(|(version, sites, permissions, _)| {
            HeldExtensionUpdate {
                version,
                sites: manifest_items(&sites),
                permissions: manifest_items(&permissions),
            }
        }),
        profiles: if let [only] = profiles.as_slice() {
            ExtensionProfiles::Single {
                enabled: enabled_in(only),
            }
        } else {
            ExtensionProfiles::Several {
                all: profiles.iter().all(enabled_in),
                enabled: profiles
                    .iter()
                    .filter(|p| enabled_in(p))
                    .map(crate::space::profile_name)
                    .collect(),
            }
        },
        in_private: entry.private,
        allowed_sites: entry.allowed_sites.clone(),
        pinned: entry.pinned,
        has_options: extension
            .as_ref()
            // SAFETY: Reads properties of a loaded extension.
            .is_some_and(|e| unsafe { e.hasOptionsPage() }),
    }
}

fn extension_name(entry: &Installed) -> String {
    // SAFETY: Reads properties of a loaded extension.
    extensions::extension(&entry.id)
        .and_then(|e| unsafe { e.displayName() })
        .map_or_else(|| tr!("extensions-unreadable"), |n| n.to_string())
}

fn extension_heading(entry: &Installed) -> String {
    let name = extension_name(entry);
    if entry.version.is_empty() {
        name
    } else {
        format!("{name}  {}", entry.version)
    }
}

fn source_text(source: &Source) -> String {
    match source {
        Source::Store(_) => tr!("extensions-source-store"),
        Source::File => tr!("extensions-source-file"),
        Source::Safari => tr!("extensions-source-safari"),
    }
}

/// "Sites it can read and change" and "Permissions" lines, skipping empty lists.
fn access_lines(sites: &[String], permissions: &[String]) -> Vec<String> {
    let mut lines = Vec::new();
    if !sites.is_empty() {
        lines.push(tr!(
            "extensions-install-sites",
            sites = join_list(&manifest_items(sites))
        ));
    }
    if !permissions.is_empty() {
        lines.push(tr!(
            "extensions-install-permissions",
            permissions = join_list(&manifest_items(permissions))
        ));
    }
    lines
}

/// Site patterns or permission names from a manifest, each on one short line.
fn manifest_items(items: &[String]) -> Vec<String> {
    items
        .iter()
        .map(|item| crate::ui::untrusted_line(item, MANIFEST_ITEM_MAX_CHARS))
        .collect()
}

/// Joins names into one line with the UI language's separator.
fn join_list(items: &[String]) -> String {
    items.join(&tr!("extensions-list-separator"))
}

/// An update of extension `name` to `version` that asks for more access (`in_place`: the
/// extension's app already updated it, and it runs without the added access until allowed).
/// Granting takes a deliberate click; keeping the current version is not offered again, so Esc
/// only closes without deciding.
fn update_confirmation(
    name: &str,
    version: &str,
    sites: &[String],
    permissions: &[String],
    in_place: bool,
) -> crate::sheet::Confirmation {
    let name = crate::ui::untrusted_line(name, MANIFEST_NAME_MAX_CHARS);
    let version = crate::ui::untrusted_line(version, MANIFEST_VERSION_MAX_CHARS);
    let (title, message, allow, keep) = if in_place {
        (
            tr!(
                "extensions-access-added-title",
                name = name.as_str(),
                version = version.as_str()
            ),
            tr!("extensions-access-added-message"),
            tr!("extensions-access-added-allow"),
            tr!("extensions-access-added-keep"),
        )
    } else {
        (
            tr!(
                "extensions-update-title",
                name = name.as_str(),
                version = version.as_str()
            ),
            tr!("extensions-update-message"),
            tr!("extensions-update-allow"),
            tr!("extensions-update-keep"),
        )
    };
    crate::sheet::Confirmation::new(
        crate::sheet::Kind::Granting,
        title,
        allow,
        tr!("extensions-cancel"),
    )
    .message(message)
    .lines(access_lines(sites, permissions))
    .alternate(keep)
}

/// Adding extension `name` (already on one line): every site and permission it asks for, the
/// permissions it asks for that are not supported, and that it applies to every space. Granting
/// all of it takes a deliberate click.
fn install_confirmation(
    name: &str,
    version: &str,
    sites: &[String],
    permissions: &[String],
    unsupported: &[String],
) -> crate::sheet::Confirmation {
    let mut lines = access_lines(sites, permissions);
    if !unsupported.is_empty() {
        lines.push(tr!(
            "extensions-install-unsupported",
            permissions = join_list(unsupported)
        ));
    }
    lines.push(tr!("extensions-install-all-spaces"));
    let title = if version.is_empty() {
        tr!("extensions-install-title-unversioned", name = name)
    } else {
        tr!("extensions-install-title", name = name, version = version)
    };
    crate::sheet::Confirmation::new(
        crate::sheet::Kind::Granting,
        title,
        tr!("extensions-add-confirm"),
        tr!("extensions-cancel"),
    )
    .lines(lines)
}

/// Removing the extension `name` (its name and version as listed).
fn remove_confirmation(name: &str) -> crate::sheet::Confirmation {
    let name =
        crate::ui::untrusted_line(name, MANIFEST_NAME_MAX_CHARS + MANIFEST_VERSION_MAX_CHARS);
    crate::sheet::Confirmation::new(
        crate::sheet::Kind::Destructive,
        tr!("extensions-remove-title", name = name),
        tr!("extensions-remove-confirm"),
        tr!("extensions-cancel"),
    )
    .message(tr!("extensions-remove-message"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn updates_asking_for_more_access_list_it_and_need_a_click() {
        let sites = vec!["https://mail.example.com/*".to_owned()];
        let c = super::update_confirmation("Mail\u{202E}Tool", "2.0", &sites, &[], false);
        assert_eq!(c.kind, crate::sheet::Kind::Granting);
        assert!(
            c.title.contains("MailTool") && c.title.contains("2.0"),
            "{}",
            c.title
        );
        assert!(
            c.lines.iter().any(|l| l.contains("mail.example.com")),
            "{:?}",
            c.lines
        );
        assert!(c.alternate.is_some());
    }

    #[test]
    fn installs_list_every_site_and_permission() {
        let sites = vec!["<all_urls>".to_owned()];
        let permissions = vec!["cookies".to_owned()];
        let c = super::install_confirmation("Reader", "1.0", &sites, &permissions, &[]);
        assert_eq!(c.kind, crate::sheet::Kind::Granting);
        assert!(c.title.contains("Reader"), "{}", c.title);
        let all = c.lines.join("\n");
        assert!(
            all.contains("<all_urls>") && all.contains("cookies"),
            "{all}"
        );
        assert_eq!(c.lines.last(), Some(&tr!("extensions-install-all-spaces")));
    }

    #[test]
    fn removing_an_extension_names_it_on_one_line() {
        let c = super::remove_confirmation("Reader\nHelper 1.2");
        assert_eq!(c.kind, crate::sheet::Kind::Destructive);
        assert!(c.title.contains("Reader Helper 1.2"), "{}", c.title);
    }

    use super::{site_access_change, without_site};

    fn hosts(list: &[&str]) -> Vec<String> {
        list.iter().map(|h| (*h).to_owned()).collect()
    }

    #[test]
    fn removing_a_site_removes_only_that_host() {
        let left = without_site(
            Some(hosts(&["a.example", "b.example", "a.example.org"])),
            "a.example",
        );
        assert_eq!(left, Some(hosts(&["b.example", "a.example.org"])));
    }

    #[test]
    fn removing_a_site_never_limits_an_extension_that_reaches_every_site() {
        assert_eq!(without_site(None, "a.example"), None);
    }

    #[test]
    fn limiting_keeps_the_allowed_sites_and_choosing_all_clears_them() {
        assert_eq!(site_access_change(true, None), Some(Some(Vec::new())));
        assert_eq!(
            site_access_change(false, Some(hosts(&["a.example"]))),
            Some(None)
        );
        assert_eq!(site_access_change(true, Some(hosts(&["a.example"]))), None);
        assert_eq!(site_access_change(false, None), None);
    }
}
