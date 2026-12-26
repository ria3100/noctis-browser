// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Groups same-site tabs under a header in the sidebar.
//!
//! Tabs outside pins and folders whose host (minus a leading www.) matches are grouped when
//! there are at least `STACK_MIN`; the header sits at the first tab's position. A group stays
//! until it drops to one tab, so closing tabs does not reshuffle the list. The header name is
//! the site name shared by the tab titles, or the host. Collapsed state is per window and not
//! saved. Sites excluded via the header's context menu are saved. Private windows never group.

use noctis_core::sidebar_rows::Row;
use noctis_core::tab_layout::Section;
use std::collections::{HashMap, HashSet};

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSBoxType, NSColor, NSImage, NSImageView, NSLineBreakMode, NSMenu, NSMenuItem,
    NSStackView, NSTextField, NSTitlePosition, NSView,
};
use objc2_foundation::{NSArray, NSSize, NSString};

use super::sidebar::{FAVICON_SIZE, default_favicon};
use super::tab_groups::{FOLDER_HEADER_HEIGHT, FolderHeaderView};
use super::{Tab, TabId, WindowController, all_controllers, save_all_sessions};
use crate::cocoa::{TargetAction, menu_item, set_represented_object};
use crate::space::SpaceId;
use crate::ui::tokens::{color, radius, spacing};
use crate::ui::{is_same_object, symbol_image};

/// Tab count that starts a group.
const STACK_MIN: usize = 3;

/// Minimum tab count that keeps an existing group.
const STACK_KEEP: usize = 2;

/// NSUserDefaults key; enabled when unset.
const DEFAULTS_ENABLED: &str = "TabStacks";

/// NSUserDefaults key: array of excluded host names.
const DEFAULTS_NEVER: &str = "TabStacksNever";

const SEPARATORS: [&str; 6] = [" | ", " · ", " – ", " — ", " - ", ": "];

#[derive(Default)]
pub(crate) struct SiteStacks {
    /// Currently grouped hosts per space, so groups survive dropping to `STACK_KEEP` tabs.
    stacked: HashMap<SpaceId, HashSet<String>>,
    collapsed: HashSet<(SpaceId, String)>,
    headers: Vec<StackHeader>,
    members: HashMap<TabId, (String, String)>,
}

struct StackHeader {
    space: SpaceId,
    host: String,
    view: Retained<FolderHeaderView>,
    icon: Retained<NSImageView>,
    title: Retained<NSTextField>,
    count: Retained<NSTextField>,
    chevron: Retained<NSImageView>,
}

/// Host used for grouping: http(s) only, lowercased, leading www. removed.
pub(crate) fn site_host(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let host = parsed.host_str()?.to_ascii_lowercase();
    Some(
        host.strip_prefix("www.")
            .map_or_else(|| host.clone(), str::to_owned),
    )
}

/// Hosts to group now: those with at least `STACK_MIN` tabs, plus previous groups with at least `STACK_KEEP`.
fn next_stacked<'a>(
    hosts: impl Iterator<Item = &'a String>,
    previous: &HashSet<String>,
    never: &[String],
) -> HashSet<String> {
    let mut counts: HashMap<&String, usize> = HashMap::new();
    for host in hosts {
        *counts.entry(host).or_default() += 1;
    }
    counts
        .into_iter()
        .filter(|(host, count)| {
            !never.contains(host)
                && (*count >= STACK_MIN || (*count >= STACK_KEEP && previous.contains(*host)))
        })
        .map(|(host, _)| host.clone())
        .collect()
}

/// The host and header name of the group each grouped tab of `rows` is in.
fn group_members(
    rows: &[Row<TabId>],
    title: impl Fn(TabId) -> Option<String>,
) -> HashMap<TabId, (String, String)> {
    let mut groups = HashMap::new();
    for row in rows {
        if let Row::Group { host, members, .. } = row {
            let titles: Vec<String> = members.iter().filter_map(|id| title(*id)).collect();
            let name = stack_name(&titles, host);
            groups.extend(members.iter().map(|id| (*id, (host.clone(), name.clone()))));
        }
    }
    groups
}

fn title_ends(title: &str) -> Option<(&str, &str)> {
    let first = SEPARATORS
        .iter()
        .filter_map(|s| title.find(s).map(|i| (i, s.len())))
        .min_by_key(|(i, _)| *i)?;
    let last = SEPARATORS
        .iter()
        .filter_map(|s| title.rfind(s).map(|i| (i, s.len())))
        .max_by_key(|(i, _)| *i)?;
    Some((title[..first.0].trim(), title[last.0 + last.1..].trim()))
}

/// Lowercase alphanumerics only, for comparing title parts with host names.
fn normalized(text: &str) -> String {
    text.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn title_candidates(title: &str) -> Vec<&str> {
    match title_ends(title) {
        Some((first, last)) if first == last => vec![first],
        Some((first, last)) => vec![first, last],
        None => vec![title.trim()],
    }
}

/// Header name, chosen in this order, falling back to the host:
/// 1. A title part equal to part of the host, excluding the TLD (github.com → "GitHub").
/// 2. A first or last title part shared by every tab; parts shared by only some tabs
///    (e.g. "Pull requests") are not necessarily the site name.
pub(super) fn stack_name(titles: &[String], host: &str) -> String {
    let labels: Vec<String> = {
        let parts: Vec<&str> = host.split('.').collect();
        parts[..parts.len().saturating_sub(1)]
            .iter()
            .map(|l| normalized(l))
            .filter(|l| l.len() >= 3)
            .collect()
    };
    let site = titles
        .iter()
        .flat_map(|t| title_candidates(t))
        .find(|c| labels.contains(&normalized(c)));
    if let Some(site) = site {
        return site.to_owned();
    }
    let ends: Vec<Option<(&str, &str)>> = titles.iter().map(|t| title_ends(t)).collect();
    // index 0 is the first part, 1 the last.
    let shared = |index: usize| -> Option<String> {
        let pick = |(first, last): (&str, &str)| if index == 0 { first } else { last }.to_owned();
        let name = pick((*ends.first()?)?);
        (!name.is_empty() && ends.iter().all(|e| e.is_some_and(|e| pick(e) == name)))
            .then_some(name)
    };
    shared(1)
        .or_else(|| shared(0))
        .unwrap_or_else(|| host.to_owned())
}

/// Title of a grouped tab without the header name, removed from either or both ends;
/// unchanged if that would leave it empty.
fn stripped_title(title: &str, name: &str) -> String {
    let mut rest = title.trim();
    if let Some((_, last)) = title_ends(rest)
        && last == name
        && let Some(i) = SEPARATORS.iter().filter_map(|s| rest.rfind(s)).max()
    {
        rest = rest[..i].trim();
    }
    if let Some((first, _)) = title_ends(rest)
        && first == name
        && let Some((i, len)) = SEPARATORS
            .iter()
            .filter_map(|s| rest.find(s).map(|i| (i, s.len())))
            .min_by_key(|(i, _)| *i)
    {
        rest = rest[i + len..].trim();
    }
    if rest.is_empty() {
        title.to_owned()
    } else {
        rest.to_owned()
    }
}

pub(crate) fn enabled() -> bool {
    let defaults = crate::defaults::store();
    let key = NSString::from_str(DEFAULTS_ENABLED);
    defaults.objectForKey(&key).is_none() || defaults.boolForKey(&key)
}

pub(crate) fn set_enabled(enabled: bool) {
    crate::defaults::store().setBool_forKey(enabled, &NSString::from_str(DEFAULTS_ENABLED));
    refresh_all();
}

pub(crate) fn never_stacked() -> Vec<String> {
    crate::defaults::store()
        .stringArrayForKey(&NSString::from_str(DEFAULTS_NEVER))
        .map_or_else(Vec::new, |hosts| {
            hosts.iter().map(|h| h.to_string()).collect()
        })
}

fn save_never(hosts: &[String]) {
    let array = NSArray::from_retained_slice(
        &hosts
            .iter()
            .map(|h| NSString::from_str(h))
            .collect::<Vec<_>>(),
    );
    // SAFETY: Stores an array of NSString, a valid property list value.
    unsafe {
        crate::defaults::store()
            .setObject_forKey(Some(&array), &NSString::from_str(DEFAULTS_NEVER));
    }
}

pub(crate) fn clear_never_stacked() {
    crate::defaults::store().removeObjectForKey(&NSString::from_str(DEFAULTS_NEVER));
    refresh_all();
}

pub(crate) fn never_stack_site(sender: &NSMenuItem) {
    if let Some((_, host)) = parse_stack_key(sender) {
        let mut hosts = never_stacked();
        if !hosts.contains(&host) {
            hosts.push(host);
            save_never(&hosts);
        }
        refresh_all();
    }
}

fn refresh_all() {
    for controller in all_controllers() {
        controller.refresh_tab_list();
        controller.refresh_settings_pane(super::settings_window::Pane::Tabs);
    }
}

fn stack_key(space: &SpaceId, host: &str) -> Retained<NSString> {
    NSString::from_str(&format!("{space}\t{host}"))
}

fn parse_stack_key(sender: &NSMenuItem) -> Option<(SpaceId, String)> {
    let key = sender
        .representedObject()?
        .downcast::<NSString>()
        .ok()?
        .to_string();
    let (space, host) = key.split_once('\t')?;
    Some((SpaceId::new(space), host.to_owned()))
}

/// Uses the saved URL while the tab sleeps.
pub(super) fn tab_url(tab: &Tab) -> String {
    match &tab.pending {
        Some(pending) => pending.url.clone(),
        None => crate::page_url::committed(&tab.web_view).unwrap_or_default(),
    }
}

/// Uses the saved title while the tab sleeps.
pub(super) fn tab_title(tab: &Tab) -> String {
    match &tab.pending {
        Some(pending) => pending.title.clone(),
        None => crate::webkit::tab_label(&tab.web_view),
    }
}

impl WindowController {
    pub(super) fn site_stack_rows(&self) -> Vec<super::settings_window::Row> {
        let mut rows = vec![super::settings_window::Row {
            title: tr!("sidebar-site-stacks"),
            description: None,
            help: Some(tr!("sidebar-site-stacks-description")),
            reveal: false,
            control: self.settings_switch(enabled(), sel!(tabStacksChanged:)),
        }];
        let never = never_stacked();
        if !never.is_empty() {
            rows.push(super::settings_window::Row {
                title: tr!("sidebar-site-stacks-never"),
                description: Some(never.join(&tr!("sidebar-list-separator"))),
                help: None,
                reveal: false,
                control: self.settings_button(
                    &tr!("sidebar-site-stacks-clear-never"),
                    sel!(clearNeverStack:),
                ),
            });
        }
        rows
    }

    /// The sidebar's rows with the site groups worked out again from the tabs as they are now,
    /// and each grouped tab's group remembered. Every redraw of the whole list starts with this;
    /// `sidebar_rows(false)` then lists the same groups.
    pub(crate) fn regroup_sites(&self) -> Vec<Row<TabId>> {
        let rows = self.sidebar_rows(true);
        let members = {
            let tabs = self.ivars().tabs.borrow();
            group_members(&rows, |id| tabs.find(id).map(tab_title))
        };
        self.ivars().site_stacks.borrow_mut().members = members;
        rows
    }

    /// The sites to group in `space` among `hosts` (its loose tabs' sites, repeated per tab).
    /// `update` remembers them, so a group stays when it drops to `STACK_KEEP` tabs.
    pub(crate) fn grouped_sites(
        &self,
        space: &SpaceId,
        hosts: &[&str],
        update: bool,
    ) -> HashSet<String> {
        let mut stacks = self.ivars().site_stacks.borrow_mut();
        let previous = stacks.stacked.get(space).cloned().unwrap_or_default();
        if !update {
            return previous;
        }
        let hosts: Vec<String> = hosts.iter().map(|h| (*h).to_owned()).collect();
        let stacked = next_stacked(hosts.iter(), &previous, &never_stacked());
        stacks.stacked.insert(space.clone(), stacked.clone());
        stacked
    }

    pub(crate) fn collapsed_groups(&self, space: &SpaceId) -> Vec<String> {
        self.ivars()
            .site_stacks
            .borrow()
            .collapsed
            .iter()
            .filter(|(s, _)| s == space)
            .map(|(_, host)| host.clone())
            .collect()
    }

    /// The header of the group of `members` (from `host`), updated.
    pub(crate) fn group_header(
        &self,
        tab_list: &NSStackView,
        space: &SpaceId,
        host: &str,
        members: &[&Tab],
        collapsed: bool,
        text_alpha: f64,
    ) -> Option<Retained<FolderHeaderView>> {
        let first = members.first()?;
        let name = self.site_stack_name(first.id)?;
        let favicon = first.favicon.clone().unwrap_or_else(default_favicon);
        let header = self.stack_header(tab_list, space, host);
        self.refresh_stack_header(
            &header,
            &name,
            members.len(),
            &favicon,
            collapsed,
            text_alpha,
        );
        Some(header)
    }

    pub(crate) fn site_stack_name(&self, id: TabId) -> Option<String> {
        self.ivars()
            .site_stacks
            .borrow()
            .members
            .get(&id)
            .map(|(_, name)| name.clone())
    }

    pub(crate) fn stacked_label(&self, id: TabId, label: String) -> String {
        match self.site_stack_name(id) {
            Some(name) => stripped_title(&label, &name),
            None => label,
        }
    }

    pub(crate) fn prune_stack_headers(&self, keep: &[(SpaceId, String)]) {
        self.ivars().site_stacks.borrow_mut().headers.retain(|h| {
            let alive = keep
                .iter()
                .any(|(s, host)| *s == h.space && *host == h.host);
            if !alive {
                h.view.removeFromSuperview();
            }
            alive
        });
    }

    pub(super) fn stack_header_chevron(
        &self,
        view: &FolderHeaderView,
    ) -> Option<Retained<NSImageView>> {
        self.ivars()
            .site_stacks
            .borrow()
            .headers
            .iter()
            .find(|h| is_same_object(&*h.view, view))
            .map(|h| h.chevron.clone())
    }

    /// Collapses or expands the site group of `host` in `space`, in this window.
    pub(crate) fn toggle_stack(&self, space: SpaceId, host: String) {
        {
            let mut stacks = self.ivars().site_stacks.borrow_mut();
            let key = (space, host);
            if !stacks.collapsed.remove(&key) {
                stacks.collapsed.insert(key);
            }
        }
        self.refresh_tab_list();
    }

    /// Called for headers that are not folder headers; returns true if a group was found.
    pub(crate) fn toggle_stack_of_header(&self, view: &FolderHeaderView) -> bool {
        let key = {
            let stacks = self.ivars().site_stacks.borrow();
            stacks
                .headers
                .iter()
                .find(|h| is_same_object(&*h.view, view))
                .map(|h| (h.space.clone(), h.host.clone()))
        };
        let Some((space, host)) = key else {
            return false;
        };
        self.toggle_stack(space, host);
        true
    }

    pub(crate) fn reveal_tab_stack(&self, id: TabId) {
        let opened = {
            let mut stacks = self.ivars().site_stacks.borrow_mut();
            let space = self
                .ivars()
                .tabs
                .borrow()
                .iter()
                .find(|t| t.id == id)
                .and_then(|t| t.scope.space().cloned());
            match (space, stacks.members.get(&id).map(|(host, _)| host.clone())) {
                (Some(space), Some(host)) => stacks.collapsed.remove(&(space, host)),
                _ => false,
            }
        };
        if opened {
            self.refresh_tab_list();
        }
    }

    fn stack_members(&self, space: &SpaceId, host: &str) -> Vec<TabId> {
        self.ivars()
            .site_stacks
            .borrow()
            .members
            .iter()
            .filter(|(_, (h, _))| h == host)
            .map(|(id, _)| *id)
            .filter(|id| {
                self.ivars()
                    .tabs
                    .borrow()
                    .iter()
                    .any(|t| t.id == *id && t.scope.space() == Some(space))
            })
            .collect()
    }

    pub(crate) fn close_tab_stack(&self, sender: &NSMenuItem) {
        if let Some((space, host)) = parse_stack_key(sender) {
            for id in self.stack_members(&space, &host) {
                self.close_tab_by_id(id);
            }
        }
    }

    pub(crate) fn move_tab_stack_to_folder(&self, sender: &NSMenuItem) {
        let Some((space, host)) = parse_stack_key(sender) else {
            return;
        };
        let members = self.stack_members(&space, &host);
        let Some(name) = members.first().and_then(|id| self.site_stack_name(*id)) else {
            return;
        };
        let folder = super::tab_groups::create_folder(&space, &name);
        {
            let mut tabs = self.ivars().tabs.borrow_mut();
            for id in &members {
                tabs.set_section(*id, Section::Folder(folder.clone()));
            }
        }
        for controller in all_controllers() {
            controller.refresh_tab_list();
        }
        save_all_sessions();
    }

    /// The site group headers, for their background under the pointer.
    pub(crate) fn stack_header_views(&self) -> Vec<Retained<FolderHeaderView>> {
        self.ivars()
            .site_stacks
            .borrow()
            .headers
            .iter()
            .map(|h| h.view.clone())
            .collect()
    }

    fn stack_header(
        &self,
        tab_list: &NSStackView,
        space: &SpaceId,
        host: &str,
    ) -> Retained<FolderHeaderView> {
        let existing = self
            .ivars()
            .site_stacks
            .borrow()
            .headers
            .iter()
            .find(|h| h.space == *space && h.host == host)
            .map(|h| h.view.clone());
        if let Some(view) = existing {
            return view;
        }
        let header = self.make_stack_header(tab_list, space, host);
        let view = header.view.clone();
        self.ivars().site_stacks.borrow_mut().headers.push(header);
        view
    }

    fn refresh_stack_header(
        &self,
        view: &FolderHeaderView,
        name: &str,
        count: usize,
        favicon: &NSImage,
        collapsed: bool,
        text_alpha: f64,
    ) {
        let stacks = self.ivars().site_stacks.borrow();
        let Some(header) = stacks
            .headers
            .iter()
            .find(|h| is_same_object(&*h.view, view))
        else {
            return;
        };
        header
            .title
            .setStringValue(&NSString::from_str(&crate::ui::display_text(name)));
        header
            .count
            .setStringValue(&NSString::from_str(&count.to_string()));
        header.icon.setImage(Some(favicon));
        for part in [&*header.title, &*header.count] {
            part.setAlphaValue(text_alpha);
        }
        header.chevron.setAlphaValue(text_alpha);
        let (symbol, label) = if collapsed {
            ("chevron.right", tr!("sidebar-expand"))
        } else {
            ("chevron.down", tr!("sidebar-collapse"))
        };
        header
            .chevron
            .setImage(symbol_image(symbol, &label).as_deref());
        let tooltip = tr!(
            "sidebar-site-stack-tooltip",
            name = name,
            host = header.host.as_str(),
            count = count
        );
        let tooltip = crate::ui::display_text(&tooltip);
        header.view.setToolTip(Some(&NSString::from_str(&tooltip)));
        header
            .view
            .setAccessibilityLabel(Some(&NSString::from_str(&tooltip)));
    }

    fn make_stack_header(
        &self,
        tab_list: &NSStackView,
        space: &SpaceId,
        host: &str,
    ) -> StackHeader {
        let mtm = self.mtm();
        // SAFETY: FolderHeaderView subclasses NSBox and is ready after init.
        let view: Retained<FolderHeaderView> =
            unsafe { msg_send![FolderHeaderView::alloc(mtm), init] };
        view.setCornerRadius(radius::ROW);
        crate::ui::hover::track_hover(&view);
        view.setBoxType(NSBoxType::Custom);
        view.setTitlePosition(NSTitlePosition::NoTitle);
        view.setBorderWidth(0.0);
        view.setFillColor(&NSColor::clearColor());
        view.setContentViewMargins(NSSize::new(0.0, 0.0));
        view.setTranslatesAutoresizingMaskIntoConstraints(false);
        let icon = NSImageView::new(mtm);
        let title = NSTextField::labelWithString(&NSString::from_str(""), mtm);
        title.setFont(Some(&super::sidebar::row_title_font()));
        title.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        title.setTextColor(Some(&color::secondary_text()));
        title.setContentCompressionResistancePriority_forOrientation(
            1.0,
            objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
        );
        let count = NSTextField::labelWithString(&NSString::from_str(""), mtm);
        count.setTextColor(Some(&color::tertiary_text()));
        let chevron = NSImageView::new(mtm);
        chevron.setContentTintColor(Some(&color::tertiary_text()));
        let views: [&NSView; 4] = [&icon, &title, &count, &chevron];
        let stack = NSStackView::stackViewWithViews(&NSArray::from_slice(&views), mtm);
        stack.setSpacing(spacing::STANDARD);
        stack.setCustomSpacing_afterView(super::sidebar::ROW_TITLE_GAP, &icon);
        stack.setTranslatesAutoresizingMaskIntoConstraints(false);
        let content = view.contentView().expect("NSBox has a content view");
        content.addSubview(&stack);
        tab_list.addArrangedSubview(&view);
        for constraint in [
            view.heightAnchor()
                .constraintEqualToConstant(FOLDER_HEADER_HEIGHT),
            view.widthAnchor()
                .constraintEqualToAnchor(&tab_list.widthAnchor()),
            icon.widthAnchor().constraintEqualToConstant(FAVICON_SIZE),
            icon.heightAnchor().constraintEqualToConstant(FAVICON_SIZE),
            stack.leadingAnchor().constraintEqualToAnchor_constant(
                &content.leadingAnchor(),
                super::sidebar::TAB_ICON_LEADING,
            ),
            stack
                .trailingAnchor()
                .constraintLessThanOrEqualToAnchor_constant(
                    &content.trailingAnchor(),
                    -spacing::STANDARD,
                ),
            stack
                .centerYAnchor()
                .constraintEqualToAnchor(&content.centerYAnchor()),
        ] {
            constraint.setActive(true);
        }
        let menu = self.stack_menu(space, host);
        // SAFETY: Only sets the header view's context menu, which the view retains.
        unsafe { view.setMenu(Some(&menu)) };
        StackHeader {
            space: space.clone(),
            host: host.to_owned(),
            view,
            icon,
            title,
            count,
            chevron,
        }
    }

    /// The menu of a site group's header.
    pub(crate) fn stack_menu(&self, space: &SpaceId, host: &str) -> Retained<NSMenu> {
        let mtm = self.mtm();
        let menu = NSMenu::new(mtm);
        let groups = [
            vec![
                (
                    tr!("sidebar-site-stack-move-to-folder"),
                    sel!(moveTabStackToFolder:),
                ),
                (tr!("sidebar-site-stack-never"), sel!(neverStackSite:)),
            ],
            vec![(tr!("sidebar-site-stack-close"), sel!(closeTabStack:))],
        ];
        for (index, group) in groups.into_iter().enumerate() {
            if index > 0 {
                menu.addItem(&NSMenuItem::separatorItem(mtm));
            }
            for (title, action) in group {
                let item = menu_item(mtm, &title, None, "");
                item.set_target_action(self, action);
                set_represented_object(&item, &stack_key(space, host));
                menu.addItem(&item);
            }
        }
        menu
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grouped_tabs_know_their_group() {
        let tab = |n: isize| TabId::from_tag(n).unwrap();
        let rows = [
            Row::Group {
                space: SpaceId::new("s"),
                host: "github.com".to_owned(),
                members: vec![tab(1), tab(2)],
                collapsed: false,
                hidden: false,
            },
            Row::Tab {
                id: tab(3),
                hidden: false,
            },
        ];
        let groups = group_members(&rows, |id| Some(format!("Page {} · GitHub", id.tag())));
        let group = Some(&("github.com".to_owned(), "GitHub".to_owned()));
        assert_eq!(groups.get(&tab(1)), group);
        assert_eq!(groups.get(&tab(2)), group);
        assert_eq!(groups.get(&tab(3)), None);
    }

    #[test]
    fn hosts_ignore_www_and_non_web() {
        assert_eq!(
            site_host("https://www.GitHub.com/a").as_deref(),
            Some("github.com")
        );
        assert_eq!(
            site_host("https://docs.google.com/").as_deref(),
            Some("docs.google.com")
        );
        assert_eq!(site_host("about:blank"), None);
        assert_eq!(site_host("noctis://settings"), None);
    }

    #[test]
    fn stacks_from_three_and_keeps_two() {
        let hosts: Vec<String> = ["a.com", "a.com", "b.com", "b.com", "b.com"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        let stacked = next_stacked(hosts.iter(), &HashSet::new(), &[]);
        assert_eq!(stacked, HashSet::from(["b.com".to_owned()]));
        // a.com was grouped before, so two tabs keep it grouped.
        let previous = HashSet::from(["a.com".to_owned()]);
        assert!(next_stacked(hosts.iter(), &previous, &[]).contains("a.com"));
        assert!(next_stacked(hosts.iter(), &HashSet::new(), &["b.com".to_owned()]).is_empty());
    }

    #[test]
    fn names_from_shared_title_part() {
        let titles: Vec<String> = [
            "Pull requests · ria/noctis - GitHub",
            "Issues · ria/noctis - GitHub",
            "GitHub",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        assert_eq!(stack_name(&titles, "github.com"), "GitHub");
        // Parts shared by only some tabs are not used.
        let titles: Vec<String> = [
            "Pull requests · ria/noctis",
            "Pull requests · tricot/kaguya",
            "ria/noctis: ブラウザ",
            "tricot",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        assert_eq!(stack_name(&titles, "github.com"), "github.com");
        let titles: Vec<String> = ["記事 A | Example News", "記事 B | Example News"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        assert_eq!(stack_name(&titles, "news.example.jp"), "Example News");
        assert_eq!(
            stack_name(&["a".into(), "b".into()], "example.com"),
            "example.com"
        );
        assert_eq!(
            stripped_title("Issues · ria/noctis - GitHub", "GitHub"),
            "Issues · ria/noctis"
        );
        assert_eq!(stripped_title("GitHub", "GitHub"), "GitHub");
        assert_eq!(
            stripped_title("GitHub - ria/noctis: A web browser · GitHub", "GitHub"),
            "ria/noctis: A web browser"
        );
        assert_eq!(stripped_title("Qiita - 記事", "Qiita"), "記事");
    }
}
