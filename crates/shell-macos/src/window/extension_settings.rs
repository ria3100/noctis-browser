// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The Extensions pane of the settings window: a box of install sources (Chrome Web Store, file,
//! Safari extensions) followed by one box per installed extension with per-space enablement,
//! private windows, toolbar pinning, options, and removal.
//!
//! Per-extension controls encode their target in the identifier as `kind:extension id[:space id]`.

use std::path::PathBuf;
use std::rc::Rc;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{MainThreadOnly, Message, sel};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertSecondButtonReturn, NSAlertStyle, NSButton,
    NSModalResponse, NSModalResponseOK, NSOpenPanel, NSPopUpButton, NSSwitch, NSTextField,
    NSUserInterfaceItemIdentification, NSView,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

use super::WindowController;
use super::settings_window::Row;
use crate::cocoa::TargetAction;
use crate::extensions::{self, Installed, PRIVATE_KEY, Source, install};

/// Width of the Chrome Web Store URL field.
const STORE_FIELD_WIDTH: f64 = 320.0;

const STORE_FIELD_HEIGHT: f64 = 24.0;

/// Identifier kinds for per-extension switches and buttons.
const KIND_SPACE: &str = "space";
const KIND_PRIVATE: &str = "private";
const KIND_PINNED: &str = "pinned";
const KIND_OPTIONS: &str = "options";
const KIND_REMOVE: &str = "remove";
const KIND_UPDATE: &str = "update";
const KIND_ACCESS: &str = "access";
/// Followed by `<id>:<host>`.
const KIND_SITE: &str = "site";

impl WindowController {
    pub(super) fn extension_sections(&self) -> Vec<(Option<String>, Vec<Row>)> {
        let mut sections = vec![(
            Some(tr!("extensions-add-heading")),
            self.extension_add_rows(),
        )];
        for entry in extensions::installed() {
            let heading = extension_heading(&entry);
            sections.push((Some(heading), self.extension_rows(&entry)));
        }
        sections
    }

    fn extension_add_rows(&self) -> Vec<Row> {
        vec![
            Row {
                title: tr!("extensions-store"),
                description: Some(tr!("extensions-store-description")),
                control: self.settings_button(&tr!("extensions-add"), sel!(addExtensionFromStore:)),
            },
            Row {
                title: tr!("extensions-file"),
                description: Some(tr!("extensions-file-description")),
                control: self
                    .settings_button(&tr!("extensions-choose"), sel!(addExtensionFromFile:)),
            },
            Row {
                title: tr!("extensions-safari"),
                description: Some(tr!("extensions-safari-description")),
                control: self.safari_extension_popup(),
            },
        ]
    }

    /// Item tags are indices into the found extensions.
    fn safari_extension_popup(&self) -> Retained<NSView> {
        let mtm = self.mtm();
        let popup = NSPopUpButton::initWithFrame_pullsDown(
            NSPopUpButton::alloc(mtm),
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0)),
            true,
        );
        // In a pull-down menu the first item is the button title.
        popup.addItemWithTitle(&NSString::from_str(&tr!("extensions-safari-add")));
        let found = install::safari_extensions();
        if found.is_empty() {
            popup.addItemWithTitle(&NSString::from_str(&tr!("extensions-safari-none")));
            if let Some(item) = popup.lastItem() {
                item.setEnabled(false);
            }
            popup.setAutoenablesItems(false);
        }
        for (index, (name, _)) in found.iter().enumerate() {
            popup.addItemWithTitle(&NSString::from_str(name));
            if let Some(item) = popup.lastItem() {
                item.setTag(isize::try_from(index).unwrap_or(0));
                item.set_target_action(self, sel!(addSafariExtension:));
            }
        }
        Retained::into_super(Retained::into_super(Retained::into_super(popup)))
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
                    permissions = join_list(&unsupported)
                ));
            }
        }
        // SAFETY: Reads properties of a loaded extension.
        let description = extension
            .as_ref()
            .and_then(|e| unsafe { e.displayDescription() })
            .map_or_else(|| tr!("extensions-no-description"), |d| d.to_string());
        let mut rows = vec![Row {
            title: description,
            description: Some(info.join("\n")),
            control: self.extension_button(&tr!("extensions-remove"), KIND_REMOVE, &entry.id),
        }];
        if let Some((version, sites, permissions)) = extensions::held_update(&entry.id) {
            rows.push(Row {
                title: tr!("extensions-update-available", version = version),
                description: Some(access_lines(&sites, &permissions).join("\n")),
                control: self.extension_button(
                    &tr!("extensions-update-review"),
                    KIND_UPDATE,
                    &entry.id,
                ),
            });
        }
        for space in crate::space::all() {
            rows.push(Row {
                title: space.name.clone(),
                description: None,
                control: self.extension_switch(
                    entry.is_enabled(&space.id),
                    &format!("{KIND_SPACE}:{}:{}", entry.id, space.id),
                ),
            });
        }
        rows.push(Row {
            title: tr!("extensions-private"),
            description: Some(tr!("extensions-private-description")),
            control: self.extension_switch(entry.private, &format!("{KIND_PRIVATE}:{}", entry.id)),
        });
        rows.extend(self.site_access_rows(entry));
        rows.push(Row {
            title: tr!("extensions-pin"),
            description: Some(tr!("extensions-pin-description")),
            control: self.extension_switch(entry.pinned, &format!("{KIND_PINNED}:{}", entry.id)),
        });
        if extension
            .as_ref()
            // SAFETY: Reads properties of a loaded extension.
            .is_some_and(|e| unsafe { e.hasOptionsPage() })
        {
            rows.push(Row {
                title: tr!("extensions-options"),
                description: Some(tr!("extensions-options-description")),
                control: self.extension_button(
                    &tr!("extensions-options-open"),
                    KIND_OPTIONS,
                    &entry.id,
                ),
            });
        }
        rows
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
                tr!("extensions-site-access-allowed-description")
            } else {
                tr!("extensions-site-access-all-description")
            }),
            control: popup,
        }];
        for host in entry.allowed_sites.iter().flatten() {
            rows.push(Row {
                title: host.clone(),
                description: None,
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
            let limited = sender.indexOfSelectedItem() == 1;
            let current = extensions::installed()
                .into_iter()
                .find(|e| e.id == id)
                .and_then(|e| e.allowed_sites);
            if limited != current.is_some() {
                extensions::set_allowed_sites(id, limited.then(|| current.unwrap_or_default()));
            }
        }
    }

    fn extension_switch(&self, on: bool, identifier: &str) -> Retained<NSView> {
        let view = self.settings_switch(on, sel!(extensionSwitchChanged:));
        view.setIdentifier(Some(&NSString::from_str(identifier)));
        view
    }

    fn extension_button(&self, title: &str, kind: &str, id: &str) -> Retained<NSView> {
        let view = self.settings_button(title, sel!(extensionButtonPressed:));
        view.setIdentifier(Some(&NSString::from_str(&format!("{kind}:{id}"))));
        view
    }

    pub(crate) fn extension_switch_changed(sender: &NSSwitch) {
        let on = sender.state() == objc2_app_kit::NSControlStateValueOn;
        let identifier = sender.identifier().map_or_default(|i| i.to_string());
        let parts: Vec<&str> = identifier.splitn(3, ':').collect();
        match parts.as_slice() {
            [KIND_SPACE, id, space] => extensions::set_enabled(id, space, on),
            [KIND_PRIVATE, id] => extensions::set_enabled(id, PRIVATE_KEY, on),
            [KIND_PINNED, id] => extensions::set_pinned(id, on),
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
                    let hosts = extensions::installed()
                        .into_iter()
                        .find(|e| e.id == id)
                        .and_then(|e| e.allowed_sites)
                        .map(|hosts| hosts.into_iter().filter(|h| h != host).collect());
                    if hosts.is_some() {
                        extensions::set_allowed_sites(id, hosts);
                    }
                }
            }
            _ => {}
        }
    }

    fn present_settings_sheet(
        &self,
        alert: &NSAlert,
        on_response: impl Fn(NSModalResponse) + 'static,
    ) {
        let Some(window) = self
            .settings_window()
            .or_else(|| self.window().map(objc2::Message::retain))
        else {
            return;
        };
        // The completion handler keeps the NSAlert alive until the sheet closes.
        let keep = alert.retain_alert();
        let handler = RcBlock::new(move |response: NSModalResponse| {
            let _ = &keep;
            on_response(response);
        });
        alert.beginSheetModalForWindow_completionHandler(&window, Some(&handler));
    }

    fn show_settings_message(&self, title: &str, message: &str) {
        let alert = NSAlert::new(self.mtm());
        alert.setMessageText(&NSString::from_str(title));
        alert.setInformativeText(&NSString::from_str(message));
        self.present_settings_sheet(&alert, |_| {});
    }

    fn confirm_remove_extension(&self, id: &str) {
        let name = extensions::installed()
            .iter()
            .find(|e| e.id == id)
            .map_or_default(extension_heading);
        let alert = NSAlert::new(self.mtm());
        alert.setAlertStyle(NSAlertStyle::Warning);
        alert.setMessageText(&NSString::from_str(&tr!(
            "extensions-remove-title",
            name = name
        )));
        alert.setInformativeText(&NSString::from_str(&tr!("extensions-remove-message")));
        let remove =
            alert.addButtonWithTitle(&NSString::from_str(&tr!("extensions-remove-confirm")));
        let cancel = alert.addButtonWithTitle(&NSString::from_str(&tr!("extensions-cancel")));
        let escape = crate::ui::cancel_by_default(&alert, &remove, &cancel);
        let id = id.to_owned();
        let mtm = self.mtm();
        self.present_settings_sheet(&alert, move |response| {
            let _ = &escape;
            if response == NSAlertFirstButtonReturn {
                extensions::remove(mtm, &id);
            }
        });
    }

    /// Asks whether to install an update that needs more access.
    fn confirm_update(&self, id: &str) {
        let Some((version, sites, permissions)) = extensions::held_update(id) else {
            return;
        };
        // SAFETY: Reads properties of a loaded extension.
        let name = extensions::extension(id)
            .and_then(|e| unsafe { e.displayName() })
            .map_or_else(|| tr!("extensions-unnamed"), |n| n.to_string());
        let alert = NSAlert::new(self.mtm());
        alert.setMessageText(&NSString::from_str(&tr!(
            "extensions-update-title",
            name = name,
            version = version
        )));
        let mut lines = vec![tr!("extensions-update-message")];
        lines.extend(access_lines(&sites, &permissions));
        alert.setInformativeText(&NSString::from_str(&lines.join("\n\n")));
        alert.addButtonWithTitle(&NSString::from_str(&tr!("extensions-update-allow")));
        alert.addButtonWithTitle(&NSString::from_str(&tr!("extensions-update-keep")));
        alert
            .addButtonWithTitle(&NSString::from_str(&tr!("extensions-cancel")))
            .setKeyEquivalent(&NSString::from_str("\u{1b}"));
        let id = id.to_owned();
        let mtm = self.mtm();
        self.present_settings_sheet(&alert, move |response| {
            if response == NSAlertFirstButtonReturn {
                extensions::accept_update(mtm, &id);
            } else if response == NSAlertSecondButtonReturn {
                extensions::decline_update(&id);
            }
        });
    }

    /// Opens the extension's options page in a tab of the front window's current space.
    fn open_extension_options(&self, id: &str) {
        let Some(front) = super::front_controller() else {
            return;
        };
        let key = if front.is_private() {
            PRIVATE_KEY.to_owned()
        } else {
            front.current_space().unwrap_or_default()
        };
        let url = extensions::contexts(&key)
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
        let space = (key != PRIVATE_KEY).then_some(key);
        front.add_tab(space, Some(&url));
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
        alert
            .addButtonWithTitle(&NSString::from_str(&tr!("extensions-cancel")))
            .setKeyEquivalent(&NSString::from_str("\u{1b}"));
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
        self.present_settings_sheet(&alert, move |response| {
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
        let (permissions, patterns) = extensions::requested_access(extension);
        let mut lines = access_lines(&patterns, &permissions);
        let unsupported = extensions::unsupported_permissions(extension);
        if !unsupported.is_empty() {
            lines.push(tr!(
                "extensions-install-unsupported",
                permissions = join_list(&unsupported)
            ));
        }
        lines.push(tr!("extensions-install-all-spaces"));
        let alert = NSAlert::new(self.mtm());
        let title = if version.is_empty() {
            tr!("extensions-install-title-unversioned", name = name)
        } else {
            tr!("extensions-install-title", name = name, version = version)
        };
        alert.setMessageText(&NSString::from_str(&title));
        alert.setInformativeText(&NSString::from_str(&lines.join("\n\n")));
        // SAFETY: Reads the loaded extension's icon to use as the sheet icon.
        unsafe {
            if let Some(icon) = extension.iconForSize(NSSize::new(64.0, 64.0)) {
                alert.setIcon(Some(&icon));
            }
        }
        alert.addButtonWithTitle(&NSString::from_str(&tr!("extensions-add-confirm")));
        alert
            .addButtonWithTitle(&NSString::from_str(&tr!("extensions-cancel")))
            .setKeyEquivalent(&NSString::from_str("\u{1b}"));
        // The completion handler is a reusable Fn, so take the pending install only once.
        let pending = Rc::new(std::cell::RefCell::new(Some(pending)));
        let this = self.retain();
        self.present_settings_sheet(&alert, move |response| {
            let Some(pending) = pending.borrow_mut().take() else {
                return;
            };
            if response != NSAlertFirstButtonReturn {
                pending.discard();
                return;
            }
            if let Err(message) = install::commit(&pending) {
                this.show_settings_message(&tr!("extensions-add-failed"), &message);
            }
        });
    }
}

fn extension_heading(entry: &Installed) -> String {
    // SAFETY: Reads properties of a loaded extension.
    let name = extensions::extension(&entry.id)
        .and_then(|e| unsafe { e.displayName() })
        .map_or_else(|| tr!("extensions-unreadable"), |n| n.to_string());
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
        Source::Safari => tr!("extensions-safari"),
    }
}

/// "Sites it can read and change" and "Permissions" lines, skipping empty lists.
fn access_lines(sites: &[String], permissions: &[String]) -> Vec<String> {
    let mut lines = Vec::new();
    if !sites.is_empty() {
        lines.push(tr!("extensions-install-sites", sites = join_list(sites)));
    }
    if !permissions.is_empty() {
        lines.push(tr!(
            "extensions-install-permissions",
            permissions = join_list(permissions)
        ));
    }
    lines
}

/// Joins names into one line with the UI language's separator.
fn join_list(items: &[String]) -> String {
    items.join(&tr!("extensions-list-separator"))
}

/// Strong reference that keeps an NSAlert alive until its sheet closes.
trait RetainAlert {
    fn retain_alert(&self) -> Retained<NSAlert>;
}

impl RetainAlert for NSAlert {
    fn retain_alert(&self) -> Retained<NSAlert> {
        objc2::Message::retain(self)
    }
}
