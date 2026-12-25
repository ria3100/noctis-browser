// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! What each settings pane shows, as sections of rows.

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{MainThreadOnly, Message, sel};
use objc2_app_kit::{
    NSAccessibility, NSBezelStyle, NSButton, NSButtonType, NSControlStateValueOff,
    NSControlStateValueOn, NSModalResponse, NSModalResponseOK, NSOpenPanel, NSPopUpButton,
    NSUserInterfaceItemIdentification, NSView,
};
use objc2_foundation::{NSDate, NSDateFormatter, NSDateFormatterStyle, NSString, NSURL};

use super::WindowController;
use super::settings::{Theme, TranslationEngine, search_engine, translation_engine};
use super::settings_window::{Pane, Row, Section};
use crate::ui::button::{Kind as ButtonKind, button as ui_button};
use crate::ui::form;
use crate::ui::tokens::color;

/// Popup button width, and the most it widens to for a long choice.
pub(super) const POPUP_WIDTH: f64 = 200.0;
pub(super) const POPUP_MAX_WIDTH: f64 = 300.0;

/// Between the space ID and the domain in a Block Again button's identifier.
const UNBLOCKED_SEPARATOR: char = '\n';

impl WindowController {
    pub(super) fn settings_sections(&self, pane: Pane) -> Vec<Section> {
        match pane {
            Pane::General => self.general_sections(),
            Pane::Appearance => vec![Section::new(
                "colors",
                Some(tr!("settings-heading-colors")),
                vec![Row {
                    title: tr!("settings-theme"),
                    description: Some(tr!("settings-theme-description")),
                    help: None,
                    reveal: false,
                    control: self.theme_popup(),
                }],
            )]
            .into_iter()
            .chain(super::sidebar_widgets::WIDGETS_ENABLED.then(|| self.widget_settings_section()))
            .collect(),
            Pane::Tabs => self.tabs_sections(),
            Pane::Browsing => self.browsing_sections(),
            Pane::Terminal => self.terminal_sections(),
            Pane::Agent => self.agent_settings_sections(),
            Pane::Privacy => self.privacy_sections(),
            Pane::Extensions => self.extension_sections(),
            // Shown above the table by show_site_permissions_pane.
            Pane::SitePermissions => vec![Section::new(
                "defaults",
                Some(tr!("settings-permission-defaults")),
                self.permission_default_rows(),
            )],
        }
    }

    fn general_sections(&self) -> Vec<Section> {
        vec![
            Section::new(
                "system",
                Some(tr!("settings-heading-system")),
                std::iter::once(self.default_browser_row())
                    .chain(self.language_rows())
                    .collect(),
            ),
            Section::new(
                "shortcuts",
                Some(tr!("settings-heading-shortcuts-help")),
                vec![
                    Row {
                        title: tr!("settings-close-window-shortcut"),
                        description: None,
                        help: Some(tr!("settings-close-window-shortcut-description")),
                        reveal: false,
                        control: self.settings_switch(
                            super::settings::close_window_shortcut_enabled(),
                            sel!(closeWindowShortcutChanged:),
                        ),
                    },
                    Row {
                        title: tr!("settings-tour"),
                        description: None,
                        help: None,
                        reveal: false,
                        control: self.settings_button(&tr!("settings-tour-show"), sel!(showTour:)),
                    },
                ],
            ),
        ]
    }

    fn tabs_sections(&self) -> Vec<Section> {
        vec![
            Section::new(
                "behavior",
                Some(tr!("settings-heading-behavior")),
                std::iter::once(Row {
                    title: tr!("settings-tab-sleep"),
                    description: None,
                    help: Some(tr!("settings-tab-sleep-description")),
                    reveal: false,
                    control: self.tab_sleep_popup(),
                })
                .chain(self.site_stack_rows())
                .collect(),
            ),
            Section::new(
                "new-tab",
                Some(tr!("settings-new-tab")),
                vec![Row {
                    title: tr!("settings-new-tab-agent"),
                    description: None,
                    help: Some(tr!("settings-new-tab-agent-description")),
                    reveal: false,
                    control: self.settings_switch(
                        super::settings::new_tab_opens_agent(),
                        sel!(newTabAgentChanged:),
                    ),
                }],
            ),
        ]
    }

    fn browsing_sections(&self) -> Vec<Section> {
        vec![
            Section::new(
                "search",
                Some(tr!("settings-search")),
                vec![
                    Row {
                        title: tr!("settings-search-engine"),
                        description: None,
                        help: None,
                        reveal: false,
                        control: self.search_engine_popup(),
                    },
                    Row {
                        title: tr!("settings-search-suggestions"),
                        description: Some(tr!("settings-search-suggestions-note")),
                        help: Some(tr!("settings-search-suggestions-description")),
                        reveal: false,
                        control: self.settings_switch(
                            super::settings::search_suggestions_enabled(),
                            sel!(searchSuggestionsChanged:),
                        ),
                    },
                ],
            ),
            Section::new(
                "downloads",
                Some(tr!("settings-downloads")),
                self.download_rows(),
            ),
            Section::new(
                "translation",
                Some(tr!("settings-translation")),
                self.translation_rows(),
            ),
            Section::new(
                "zoom",
                Some(tr!("settings-page-zoom")),
                self.zoom_settings_rows(),
            ),
            Section::new(
                "video",
                Some(tr!("settings-heading-video")),
                vec![Row {
                    title: tr!("settings-auto-picture-in-picture"),
                    description: None,
                    help: Some(tr!("settings-auto-picture-in-picture-description")),
                    reveal: false,
                    control: self.settings_switch(
                        super::picture_in_picture::auto_enabled(),
                        sel!(autoPictureInPictureChanged:),
                    ),
                }],
            ),
        ]
    }

    fn terminal_sections(&self) -> Vec<Section> {
        vec![
            Section::new("terminal", None, vec![self.use_terminal_row()]),
            Section::new(
                "appearance",
                Some(tr!("settings-heading-terminal-appearance")),
                self.terminal_appearance_rows(),
            ),
            Section::new(
                "behavior",
                Some(tr!("settings-heading-behavior")),
                self.terminal_behavior_rows(),
            ),
        ]
    }

    fn privacy_sections(&self) -> Vec<Section> {
        let unblocked = self.unblocked_site_rows();
        let mut unblocked_section = Section::new(
            "unblocked",
            Some(tr!("settings-unblocked-sites")),
            Vec::new(),
        );
        if unblocked.is_empty() {
            unblocked_section.description = Some(tr!("settings-unblocked-none"));
        } else {
            unblocked_section.rows = unblocked;
        }
        vec![
            Section::new(
                "protection",
                Some(tr!("settings-heading-protection")),
                vec![
                    Row {
                        title: tr!("settings-content-blocking"),
                        description: None,
                        help: Some(tr!("settings-content-blocking-description")),
                        reveal: false,
                        control: self.settings_switch(
                            crate::content_blocker::enabled(),
                            sel!(contentBlockingChanged:),
                        ),
                    },
                    self.cookie_consent_row(),
                    Row {
                        title: tr!("settings-https-only"),
                        description: None,
                        help: Some(tr!("settings-https-only-description")),
                        reveal: false,
                        control: self
                            .settings_switch(crate::https_only::enabled(), sel!(httpsOnlyChanged:)),
                    },
                ],
            ),
            unblocked_section,
            self.filter_list_section(),
            Section::new(
                "browsing-data",
                Some(tr!("settings-browsing-data")),
                vec![Row {
                    title: tr!("settings-clear-browsing-data"),
                    description: Some(tr!("settings-clear-browsing-data-description")),
                    help: None,
                    reveal: false,
                    control: self.settings_button_of(
                        ButtonKind::Destructive,
                        &tr!("settings-clear"),
                        sel!(clearBrowsingData:),
                    ),
                }],
            ),
        ]
    }

    fn use_terminal_row(&self) -> Row {
        Row {
            title: tr!("settings-use-terminal"),
            description: Some(tr!("settings-use-terminal-note")),
            help: Some(tr!("settings-use-terminal-description")),
            reveal: false,
            control: self.settings_switch(
                super::settings::terminal_enabled(),
                sel!(useTerminalChanged:),
            ),
        }
    }

    /// What sites without their own decision get for each permission: ask, or deny.
    pub(super) fn permission_default_rows(&self) -> Vec<Row> {
        let ask = tr!("privacy-choice-ask");
        let deny = tr!("privacy-deny");
        crate::site_permissions::WITH_DEFAULT
            .iter()
            .enumerate()
            .map(|(index, &permission)| {
                let denied = crate::site_permissions::deny_by_default(permission);
                let popup = form::popup(
                    self.mtm(),
                    &[(&ask, 0), (&deny, 1)],
                    usize::from(denied),
                    self,
                    sel!(permissionDefaultChanged:),
                    POPUP_WIDTH,
                );
                popup.setTag(isize::try_from(index).unwrap_or(-1));
                Row {
                    title: permission.title(),
                    description: None,
                    help: None,
                    reveal: false,
                    control: Retained::into_super(Retained::into_super(Retained::into_super(
                        popup,
                    ))),
                }
            })
            .collect()
    }

    /// Sites where blocking was turned off with the shield button, each with Block Again. Labeled
    /// with the profile the exception belongs to when there are several.
    fn unblocked_site_rows(&self) -> Vec<Row> {
        let several = crate::space::has_several_profiles();
        crate::space::profiles()
            .into_iter()
            .flat_map(|profile| {
                let title = several.then(|| crate::space::profile_name(&profile));
                crate::content_blocker::exceptions_of(&profile)
                    .into_iter()
                    .map(move |domain| (profile.clone(), title.clone(), domain))
            })
            .map(|(profile, title, domain)| {
                let again = ui_button(
                    self.mtm(),
                    ButtonKind::Normal,
                    &tr!("settings-block-again"),
                    self,
                    sel!(blockSiteAgain:),
                );
                again.setIdentifier(Some(&NSString::from_str(&format!(
                    "{profile}{UNBLOCKED_SEPARATOR}{domain}"
                ))));
                Row {
                    title: domain,
                    description: title,
                    help: None,
                    reveal: true,
                    control: Retained::into_super(Retained::into_super(again)),
                }
            })
            .collect()
    }

    /// A Block Again button was pressed: removes that site's exception in its profile.
    pub(crate) fn block_site_again(sender: &NSButton) {
        let Some(identifier) = sender.identifier().map(|i| i.to_string()) else {
            return;
        };
        let Some((profile, domain)) = identifier.split_once(UNBLOCKED_SEPARATOR) else {
            return;
        };
        Self::block_again(profile, domain);
    }

    /// Removes `domain`'s exception in `profile`, if it still has one.
    pub(crate) fn block_again(profile: &str, domain: &str) {
        let profile = crate::space::ProfileId::new(profile);
        if crate::content_blocker::exceptions_of(&profile)
            .iter()
            .any(|d| d == domain)
        {
            let scope = crate::space::DataScope::Profile(profile);
            crate::content_blocker::toggle_exception(&scope, domain);
            for controller in super::all_controllers() {
                controller.refresh_blocker_button();
                controller.refresh_settings_pane(Pane::Privacy);
            }
        }
    }

    /// The last update and Update Now, then each list's status under Details when expanded.
    fn filter_list_section(&self) -> Section {
        let date = filter_list_date;
        let status = |updated: Option<i64>, failed: bool, downloading: bool| {
            if downloading {
                tr!("settings-filter-list-updating")
            } else {
                match (updated.map(&date), failed) {
                    (Some(date), false) => tr!("settings-filter-list-updated", date = date),
                    (Some(date), true) => tr!("settings-filter-list-failed", date = date),
                    (None, _) => tr!("settings-filter-list-never"),
                }
            }
        };
        let lists = crate::content_filters::statuses();
        let latest = lists.iter().filter_map(|list| list.updated).max();
        let update = ui_button(
            self.mtm(),
            ButtonKind::Normal,
            &tr!("settings-filter-lists-update"),
            self,
            sel!(updateFilterLists:),
        );
        update.setEnabled(
            crate::content_blocker::enabled() && !crate::content_filters::is_downloading(),
        );
        let details = NSButton::new(self.mtm());
        details.setBezelStyle(NSBezelStyle::Disclosure);
        details.setButtonType(NSButtonType::PushOnPushOff);
        details.setTitle(&NSString::new());
        details.setAccessibilityLabel(Some(&NSString::from_str(&tr!(
            "settings-filter-lists-details"
        ))));
        let expanded = self.filter_list_details_shown();
        details.setState(if expanded {
            NSControlStateValueOn
        } else {
            NSControlStateValueOff
        });
        crate::cocoa::TargetAction::set_target_action(
            &**details,
            self,
            sel!(toggleFilterListDetails:),
        );
        let mut section = Section::new(
            "filter-lists",
            Some(tr!("settings-filter-lists")),
            vec![
                Row {
                    title: tr!("settings-filter-lists-last-update"),
                    description: Some(status(
                        latest,
                        lists.iter().any(|list| list.failed),
                        crate::content_filters::is_downloading(),
                    )),
                    help: Some(tr!("settings-filter-lists-description")),
                    reveal: false,
                    control: Retained::into_super(Retained::into_super(update)),
                },
                Row {
                    title: tr!("settings-filter-lists-details"),
                    description: None,
                    help: None,
                    reveal: false,
                    control: Retained::into_super(Retained::into_super(details)),
                },
            ],
        );
        if expanded {
            let rows = lists
                .iter()
                .map(|list| {
                    let label = objc2_app_kit::NSTextField::labelWithString(
                        &NSString::from_str(&status(list.updated, list.failed, list.downloading)),
                        self.mtm(),
                    );
                    label.setTextColor(Some(&color::secondary_text()));
                    Row {
                        title: list.name.to_owned(),
                        description: None,
                        help: None,
                        reveal: false,
                        control: Retained::into_super(Retained::into_super(label)),
                    }
                })
                .collect();
            section.children.push((1, rows));
        }
        section
    }

    fn download_rows(&self) -> Vec<Row> {
        let folder = super::settings::download_folder();
        let shown =
            NSString::from_str(&folder.to_string_lossy()).stringByAbbreviatingWithTildeInPath();
        vec![
            Row {
                title: tr!("settings-download-folder"),
                description: Some(shown.to_string()),
                help: None,
                reveal: false,
                control: self.settings_button(
                    &tr!("settings-download-folder-choose"),
                    sel!(chooseDownloadFolder:),
                ),
            },
            Row {
                title: tr!("settings-download-ask"),
                description: None,
                help: Some(tr!("settings-download-ask-description")),
                reveal: false,
                control: self.settings_switch(
                    super::settings::ask_where_to_save(),
                    sel!(downloadAskChanged:),
                ),
            },
        ]
    }

    /// Lets the user pick the folder downloads are saved to.
    pub(crate) fn choose_download_folder(&self) {
        let Some(window) = self.settings_window() else {
            return;
        };
        let panel = NSOpenPanel::openPanel(self.mtm());
        panel.setCanChooseFiles(false);
        panel.setCanChooseDirectories(true);
        panel.setCanCreateDirectories(true);
        panel.setAllowsMultipleSelection(false);
        panel.setPrompt(Some(&NSString::from_str(&tr!(
            "settings-download-folder-select"
        ))));
        let folder = super::settings::download_folder();
        panel.setDirectoryURL(Some(&NSURL::fileURLWithPath(&NSString::from_str(
            &folder.to_string_lossy(),
        ))));
        let this = self.retain();
        let chosen = panel.clone();
        let handler = RcBlock::new(move |response: NSModalResponse| {
            if response != NSModalResponseOK {
                return;
            }
            if let Some(path) = chosen.URL().and_then(|u| u.path()) {
                super::settings::set_download_folder(std::path::Path::new(&path.to_string()));
                this.refresh_settings_pane(Pane::Browsing);
            }
        });
        panel.beginSheetModalForWindow_completionHandler(&window, &handler);
    }

    fn default_browser_row(&self) -> Row {
        let is_default = super::settings::is_default_browser();
        let button = ui_button(
            self.mtm(),
            ButtonKind::Normal,
            &tr!("settings-default-browser-make"),
            self,
            sel!(makeDefaultBrowser:),
        );
        button.setEnabled(!is_default);
        Row {
            title: tr!("settings-default-browser"),
            description: is_default.then(|| tr!("settings-default-browser-is-default")),
            help: Some(tr!("settings-default-browser-description")),
            reveal: false,
            control: Retained::into_super(Retained::into_super(button)),
        }
    }

    fn language_rows(&self) -> Vec<Row> {
        let chosen = crate::i18n::chosen_language();
        let system = tr!("settings-language-system");
        let mut items: Vec<(&str, isize)> = vec![(&system, -1)];
        items.extend(
            crate::i18n::LANGUAGES
                .iter()
                .zip(0..)
                .map(|((_, name), tag)| (*name, tag)),
        );
        let selected = chosen
            .and_then(|code| crate::i18n::LANGUAGES.iter().position(|(c, _)| *c == code))
            .map_or(0, |index| index + 1);
        let popup = self.settings_popup(&items, selected, sel!(languageChanged:));
        // The setting is per user, so a temporary profile leaves it alone.
        if crate::profile::is_temporary()
            && let Some(popup) = popup.downcast_ref::<NSPopUpButton>()
        {
            popup.setEnabled(false);
        }
        let mut rows = vec![Row {
            title: tr!("settings-language"),
            description: Some(tr!("settings-language-note")),
            help: Some(tr!("settings-language-description")),
            reveal: false,
            control: popup,
        }];
        if crate::i18n::restart_needed() {
            rows.push(Row {
                title: tr!("settings-language-restart-title"),
                description: None,
                help: None,
                reveal: false,
                control: self.settings_button(&tr!("settings-language-restart"), sel!(restartApp:)),
            });
        }
        rows
    }

    fn tab_sleep_popup(&self) -> Retained<NSView> {
        let titles: Vec<String> = super::tab_sleep::CHOICES
            .iter()
            .map(|&minutes| match minutes {
                0 => tr!("settings-tab-sleep-never"),
                m if m < 60 => tr!("settings-tab-sleep-minutes", minutes = m),
                m => tr!("settings-tab-sleep-hours", hours = m / 60),
            })
            .collect();
        let items: Vec<(&str, isize)> = titles.iter().map(|t| (t.as_str(), 0)).collect();
        let current = super::tab_sleep::minutes();
        let selected = super::tab_sleep::CHOICES
            .iter()
            .position(|&m| m == current)
            .unwrap_or(0);
        self.settings_popup(&items, selected, sel!(tabSleepChanged:))
    }

    fn search_engine_popup(&self) -> Retained<NSView> {
        let current = search_engine();
        let items: Vec<(&str, isize)> = noctis_core::SearchEngine::ALL
            .iter()
            .map(|engine| (engine.name(), 0))
            .collect();
        let selected = noctis_core::SearchEngine::ALL
            .iter()
            .position(|engine| *engine == current)
            .unwrap_or(0);
        self.settings_popup(&items, selected, sel!(searchEngineChanged:))
    }

    /// The engine, and the model while an agent translates.
    fn translation_rows(&self) -> Vec<Row> {
        let mut rows = vec![Row {
            title: tr!("settings-page-translation"),
            description: Some(tr!("settings-page-translation-description")),
            help: None,
            reveal: false,
            control: self.translation_popup(),
        }];
        if let Some(kind) = translation_engine().agent() {
            let current = super::settings::translation_model(kind);
            let models = kind.models();
            let items: Vec<(&str, isize)> = models.iter().map(|c| (c.title, 0)).collect();
            let selected = models.iter().position(|c| c.id == current).unwrap_or(0);
            rows.push(Row {
                title: tr!("settings-translation-model"),
                description: Some(tr!("settings-translation-model-description")),
                help: None,
                reveal: false,
                control: self.settings_popup(&items, selected, sel!(translationModelChanged:)),
            });
        }
        rows
    }

    fn translation_popup(&self) -> Retained<NSView> {
        let current = translation_engine();
        let titles: Vec<String> = TranslationEngine::ALL.iter().map(|e| e.title()).collect();
        let items: Vec<(&str, isize)> = titles.iter().map(|title| (title.as_str(), 0)).collect();
        let selected = TranslationEngine::ALL
            .iter()
            .position(|engine| *engine == current)
            .unwrap_or(0);
        self.settings_popup(&items, selected, sel!(translationEngineChanged:))
    }

    fn theme_popup(&self) -> Retained<NSView> {
        let current = Theme::load();
        let titles: Vec<(String, isize)> = Theme::ALL
            .iter()
            .map(|theme| (theme.title(), theme.tag()))
            .collect();
        let items: Vec<(&str, isize)> = titles.iter().map(|(t, tag)| (t.as_str(), *tag)).collect();
        let selected = Theme::ALL.iter().position(|t| *t == current).unwrap_or(0);
        self.settings_popup(&items, selected, sel!(themeChanged:))
    }
}

/// When a filter list was updated (UNIX seconds), as the settings show it in the UI language.
pub(crate) fn filter_list_date(seconds: i64) -> String {
    let formatter = NSDateFormatter::new();
    formatter.setDateStyle(NSDateFormatterStyle::MediumStyle);
    formatter.setTimeStyle(NSDateFormatterStyle::ShortStyle);
    formatter.setLocale(Some(&super::sidebar_widgets::clock_locale()));
    #[expect(clippy::cast_precision_loss, reason = "UNIX seconds")]
    let date = NSDate::dateWithTimeIntervalSince1970(seconds as f64);
    formatter.stringFromDate(&date).to_string()
}
