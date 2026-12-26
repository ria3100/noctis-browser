// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! New tab page, overlaid on tabs that have nothing loaded. Each such tab has its own, so both
//! sides of Split View can show one and keep what was typed there.
//!
//! A search field (default engine; URLs also accepted) above a grid of the space's shortcuts and
//! the space's recently closed tabs. Drawn natively rather than as a web page so pages cannot
//! reach it.

mod swift;

use std::cell::{Cell, OnceCell, RefCell};

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSImage, NSTextField, NSView, NSVisualEffectView};
use objc2_foundation::{
    NSCalendar, NSDate, NSDateFormatter, NSDateFormatterStyle, NSObject, NSObjectProtocol, NSPoint,
    NSRect,
};
use objc2_web_kit::WKWebView;

use crate::cocoa::WebViewExt;
use crate::shortcuts;
use crate::space::SpaceId;
use crate::ui::tokens::radius;
use crate::window::{Tab, TabId, WindowController, all_controllers, controller_for_view};

const FIELD_RETRIES: u8 = 20;
const FIELD_RETRY_SECONDS: f64 = 0.05;

/// Recently closed tabs listed.
pub(crate) const MAX_RECENT: usize = 3;

/// Pages a window keeps for its empty tabs, shown or not.
const MAX_PAGES: usize = 4;

/// A recently closed tab listed on the page.
pub(crate) struct RecentTab {
    /// The ID it got when it closed.
    pub(crate) id: u64,
    pub(crate) url: String,
    pub(crate) title: String,
    pub(crate) favicon: Option<Retained<NSImage>>,
    pub(crate) closed_at: Retained<NSDate>,
}

#[derive(Default)]
pub(crate) struct NewTabPageIvars {
    tab: Cell<TabId>,
    root: OnceCell<Retained<NSVisualEffectView>>,
    time_formatter: OnceCell<Retained<NSDateFormatter>>,
    /// `None` in private windows, which show no shortcuts.
    space: RefCell<Option<SpaceId>>,
    /// The screen that fills the page.
    swift: OnceCell<crate::swift_ui::SwiftView>,
    /// What the page shows.
    shown: RefCell<Option<crate::swift_ui::contract::NewTabSnapshot>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisNewTabPage"]
    #[ivars = NewTabPageIvars]
    pub(crate) struct NewTabPage;

    unsafe impl NSObjectProtocol for NewTabPage {}
);

impl NewTabPage {
    pub(crate) fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this: Retained<Self> = {
            let this = Self::alloc(mtm).set_ivars(NewTabPageIvars::default());
            // SAFETY: Calls NSObject's `init`.
            unsafe { msg_send![super(this), init] }
        };
        this.build();
        this
    }

    pub(crate) fn view(&self) -> &NSVisualEffectView {
        self.ivars().root.get().expect("built in new")
    }

    pub(crate) fn tab(&self) -> TabId {
        self.ivars().tab.get()
    }

    /// The search field, where the keyboard enters the page.
    fn entry(&self) -> Option<Retained<NSView>> {
        text_field_in(self.view())
    }

    /// Makes this the page of `tab`; the screen drops what was typed for another tab.
    fn stand_for(&self, tab: TabId) {
        self.ivars().tab.set(tab);
    }

    /// Opens what was typed in the search field; false if it is neither a location nor a search.
    fn submit(&self, text: &str) -> bool {
        let Some(controller) = controller_for_view(self.view()) else {
            return false;
        };
        if let Some(location) = super::settings_window::parse_settings_url(text) {
            controller.open_settings_location(&location);
            return true;
        }
        if let Some(url) = noctis_core::resolve_location(text, crate::window::search_engine()) {
            controller.open_from_new_tab_page(self.tab(), &url);
            return true;
        }
        false
    }

    fn open_url(&self, url: &str) {
        if let Ok(url) = url::Url::parse(url)
            && let Some(controller) = controller_for_view(self.view())
        {
            controller.open_from_new_tab_page(self.tab(), &url);
        }
    }

    fn build(&self) {
        // Same backdrop as the chat column: tinted desktop blur whose density follows the window's active state.
        let root = crate::ui::chrome_backdrop(self.mtm());
        crate::ui::round_corners(&root, radius::PANEL);
        if !self.build_swift(&root) {
            eprintln!("noctis: could not make the new tab page");
        }
        let _ = self.ivars().root.set(root);
    }

    /// Shows the shortcuts of `space` (`None` shows none) and lists `recent`. Nothing is rebuilt
    /// if that is already shown: this also runs while a button on the page is being pressed.
    pub(crate) fn show_space(&self, space: Option<&SpaceId>, recent: &[RecentTab]) {
        self.ivars().space.replace(space.cloned());
        let snapshot = self.snapshot(recent);
        if self.ivars().shown.borrow().as_ref() == Some(&snapshot) {
            return;
        }
        if let Some(swift) = self.ivars().swift.get() {
            swift.update(&snapshot);
        }
        self.ivars().shown.replace(Some(snapshot));
    }

    /// The time alone for today, else the day and the time.
    fn closed_time(&self, date: &NSDate) -> String {
        let formatter = self.ivars().time_formatter.get_or_init(|| {
            let formatter = NSDateFormatter::new();
            formatter.setDoesRelativeDateFormatting(true);
            formatter.setLocale(Some(&crate::library::ui_locale()));
            formatter
        });
        let today = NSCalendar::currentCalendar().isDateInToday(date);
        formatter.setDateStyle(if today {
            NSDateFormatterStyle::NoStyle
        } else {
            NSDateFormatterStyle::ShortStyle
        });
        formatter.setTimeStyle(NSDateFormatterStyle::ShortStyle);
        formatter.stringFromDate(date).to_string()
    }

    /// Sheet for adding (`index` is `None`) or editing a shortcut.
    fn edit(&self, index: Option<usize>) {
        let Some(space) = self.ivars().space.borrow().clone() else {
            return;
        };
        let Some(controller) = controller_for_view(self.view()) else {
            return;
        };
        let current = index.and_then(|i| shortcuts::list(&space).into_iter().nth(i));
        let confirmation = shortcut_confirmation(current.as_ref().map(|c| (&*c.title, &*c.url)));
        controller.confirm(&confirmation, move |reply| {
            let [title, address] = reply.texts.as_slice() else {
                return;
            };
            let Some(url) = noctis_core::resolve_location(address, crate::window::search_engine())
                .filter(|u| matches!(u.scheme(), "http" | "https"))
            else {
                return;
            };
            let title = match title.trim() {
                "" => url
                    .host_str()
                    .unwrap_or(url.as_str())
                    .trim_start_matches("www.")
                    .to_owned(),
                title => title.to_owned(),
            };
            match (index, &current) {
                (Some(index), Some(current)) => {
                    // Skipped if the list changed so that `index` is another shortcut.
                    let unchanged = shortcuts::list(&space)
                        .get(index)
                        .is_some_and(|s| s.url == current.url && s.title == current.title);
                    if unchanged {
                        shortcuts::update(&space, index, &title, url.as_str());
                    }
                }
                (Some(_), None) => {}
                (None, _) => shortcuts::add(&space, &title, url.as_str()),
            }
        });
    }
}

/// The first text field inside `view`.
fn text_field_in(view: &NSView) -> Option<Retained<NSView>> {
    view.subviews().iter().find_map(|child| {
        if child.downcast_ref::<NSTextField>().is_some() {
            Some(child)
        } else {
            text_field_in(&child)
        }
    })
}

impl WindowController {
    /// Loads `url` in `tab`, whose new tab page asked for it, and focuses the page.
    pub(crate) fn open_from_new_tab_page(&self, tab: TabId, url: &url::Url) {
        let web_view = self
            .ivars()
            .tabs
            .borrow()
            .find(tab)
            .map(|t| t.web_view.clone());
        if let Some(web_view) = web_view {
            self.focus_split_web_view(&web_view);
            crate::webkit::load_for_user(&web_view, url);
            if let Some(window) = self.ivars().window.get() {
                window.makeFirstResponder(Some(&web_view));
            }
        }
    }

    /// Overlays a new tab page on each shown tab (both in Split View) that has nothing loaded.
    pub(crate) fn refresh_new_tab_page(&self) {
        let ivars = self.ivars();
        let (shown, empty) = {
            let tabs = ivars.tabs.borrow();
            let empty: Vec<TabId> = tabs.iter().filter(|t| is_empty(t)).map(|t| t.id).collect();
            let shown: Vec<(TabId, Option<SpaceId>)> = [self.active_tab(), self.split_partner()]
                .into_iter()
                .flatten()
                .filter(|id| empty.contains(id))
                .filter_map(|id| tabs.find(id).map(|t| (id, t.scope.space().cloned())))
                .collect();
            (shown, empty)
        };
        let shown_tabs: Vec<TabId> = shown.iter().map(|(id, _)| *id).collect();
        self.assign_new_tab_pages(&shown_tabs, &empty);
        let pages = ivars.new_tab_pages.borrow().clone();
        for (tab, space) in &shown {
            if let Some(page) = pages.iter().find(|p| p.tab() == *tab) {
                page.show_space(space.as_ref(), &self.recent_closed_tabs(space.as_ref()));
            }
        }
        self.layout_new_tab_page(self.page_area());
        self.cover_blank_pages_left_for_a_load(&shown_tabs);
        self.set_new_tab_pages(shown_tabs);
        ivars.new_tab_field_retries.set(FIELD_RETRIES);
        self.link_new_tab_page_fields();
    }

    /// Tab goes from the address bar to the active side's search field, and between the fields of
    /// the two sides of Split View.
    fn link_new_tab_page_fields(&self) {
        let entry = self
            .active_tab()
            .and_then(|tab| self.new_tab_page_entry(tab));
        if let Some(address_bar) = self.ivars().address_bar.get() {
            // SAFETY: Both fields are in this window; AppKit clears the link when either goes away.
            unsafe { address_bar.setNextKeyView(entry.as_deref()) };
        }
        let fields: Vec<_> = self
            .ivars()
            .new_tab_pages
            .borrow()
            .iter()
            .filter(|page| !page.view().isHidden())
            .map(|page| page.entry())
            .collect();
        if fields.iter().any(Option::is_none) {
            self.link_new_tab_page_fields_later();
        }
        let fields: Vec<_> = fields.into_iter().flatten().collect();
        for (index, field) in fields.iter().enumerate() {
            let next = &fields[(index + 1) % fields.len()];
            let next = (fields.len() > 1).then_some(&**next);
            // SAFETY: Both fields are in this window; AppKit clears the link when either goes away.
            unsafe { field.setNextKeyView(next) };
        }
    }

    /// A search field may appear only after its page is laid out. One wait runs at a time, however
    /// often the pages are refreshed meanwhile.
    fn link_new_tab_page_fields_later(&self) {
        let ivars = self.ivars();
        let retries = ivars.new_tab_field_retries.get();
        if retries == 0 || ivars.new_tab_field_waiting.replace(true) {
            return;
        }
        ivars.new_tab_field_retries.set(retries - 1);
        let this = objc2::Message::retain(self);
        crate::cocoa::after(FIELD_RETRY_SECONDS, move || {
            this.ivars().new_tab_field_waiting.set(false);
            this.link_new_tab_page_fields();
        });
    }

    /// The search field of the new tab page `tab` shows, if it shows one.
    fn new_tab_page_entry(&self, tab: TabId) -> Option<Retained<NSView>> {
        if !self.ivars().state.shows_new_tab_page(tab) {
            return None;
        }
        let pages = self.ivars().new_tab_pages.borrow();
        pages.iter().find(|page| page.tab() == tab)?.entry()
    }

    /// Focuses the search field of the new tab page over `web_view`; false if none covers it.
    pub(crate) fn focus_new_tab_page_over(&self, web_view: &WKWebView) -> bool {
        let field = self
            .tab_of(web_view)
            .and_then(|tab| self.new_tab_page_entry(tab));
        field
            .zip(self.ivars().window.get())
            .is_some_and(|(field, window)| window.makeFirstResponder(Some(&field)))
    }

    /// A blank document is white, and would show until the page being loaded draws.
    fn cover_blank_pages_left_for_a_load(&self, shown: &[TabId]) {
        let state = &self.ivars().state;
        let left: Vec<_> = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .filter(|t| state.shows_new_tab_page(t.id) && !shown.contains(&t.id))
            .map(|t| t.web_view.clone())
            .collect();
        for web_view in left {
            let blank = crate::page_url::committed(&web_view)
                .is_some_and(|url| crate::page_url::is_blank(&url));
            if blank && web_view.is_loading() {
                crate::page_backdrop::notify(&web_view, crate::page_backdrop::Event::Emptied);
            }
        }
    }

    /// Gives every tab in `shown` a page. Tabs in `empty` keep theirs while there is room, so
    /// switching between them neither rebuilds a page nor loses what was typed.
    fn assign_new_tab_pages(&self, shown: &[TabId], empty: &[TabId]) {
        let ivars = self.ivars();
        let owners: Vec<TabId> = ivars
            .new_tab_pages
            .borrow()
            .iter()
            .map(|p| p.tab())
            .collect();
        let plan = plan_pages(&owners, shown, empty);
        for (tab, index) in plan.reuse {
            ivars.new_tab_pages.borrow()[index].stand_for(tab);
        }
        for tab in plan.make {
            let page = self.make_new_tab_page();
            page.stand_for(tab);
            ivars.new_tab_pages.borrow_mut().push(page);
        }
        for index in plan.drop.into_iter().rev() {
            let page = ivars.new_tab_pages.borrow_mut().remove(index);
            page.view().removeFromSuperview();
        }
    }

    /// The user pressed `target`: if it is in the new tab page on the other side of Split View,
    /// that side becomes active, as when its web page is pressed.
    pub(crate) fn press_new_tab_page(&self, target: &NSView) {
        if let Some(web_view) = self.other_new_tab_page_with(target) {
            if let Some(window) = self.ivars().window.get() {
                window.makeFirstResponder(Some(&web_view));
            }
            self.focus_split_web_view(&web_view);
        }
    }

    /// A field or button in the new tab page on the other side of Split View got the focus (Tab
    /// key, `VoiceOver`): that side becomes active.
    pub(crate) fn activate_focused_new_tab_page(&self) {
        let focused = self
            .ivars()
            .window
            .get()
            .and_then(|w| w.firstResponder())
            .and_then(|r| r.downcast::<NSView>().ok());
        if let Some(focused) = focused
            && let Some(web_view) = self.other_new_tab_page_with(&focused)
        {
            self.focus_split_web_view(&web_view);
        }
    }

    /// The web view of the inactive Split View side if `view` is in its new tab page.
    fn other_new_tab_page_with(&self, view: &NSView) -> Option<Retained<WKWebView>> {
        let partner = self.split_partner()?;
        if !self.ivars().state.shows_new_tab_page(partner) {
            return None;
        }
        let inside = self
            .ivars()
            .new_tab_pages
            .borrow()
            .iter()
            .any(|page| page.tab() == partner && view.isDescendantOf(page.view()));
        if !inside {
            return None;
        }
        let tabs = self.ivars().tabs.borrow();
        tabs.find(partner).map(|t| t.web_view.clone())
    }

    /// The newest closed tabs of `space` for the new tab page; none in private windows.
    fn recent_closed_tabs(&self, space: Option<&SpaceId>) -> Vec<RecentTab> {
        if self.is_private() || space.is_none() {
            return Vec::new();
        }
        self.ivars()
            .closed_tabs
            .borrow()
            .iter()
            .rev()
            .filter(|closed| closed.saved.space.as_ref() == space)
            .take(MAX_RECENT)
            .map(|closed| RecentTab {
                id: closed.id,
                url: closed.saved.url.clone(),
                title: closed.saved.title.clone(),
                favicon: closed.favicon.clone(),
                closed_at: closed.closed_at.clone(),
            })
            .collect()
    }

    /// Reopens the closed tab `id` if this window still has it, in place of `blank`, whose page
    /// asked for it, unless that tab is in Split View.
    pub(crate) fn reopen_closed_tab_from_new_tab_page(&self, blank: TabId, id: u64) {
        let position = self
            .ivars()
            .closed_tabs
            .borrow()
            .iter()
            .position(|closed| closed.id == id);
        let Some(position) = position else {
            return;
        };
        let replaces = self.split_partner_of(blank).is_none();
        self.reopen_closed_tab_at(position);
        if replaces {
            self.close_tab_by_id(blank);
        }
    }

    /// Whether the active tab shows the new tab page.
    pub(crate) fn new_tab_page_active(&self) -> bool {
        self.active_tab()
            .is_some_and(|tab| self.ivars().state.shows_new_tab_page(tab))
    }

    /// A new page above the page area, hidden until shown.
    fn make_new_tab_page(&self) -> Retained<NewTabPage> {
        let ivars = self.ivars();
        let page = NewTabPage::new(self.mtm());
        page.view().setHidden(true);
        if let Some(window) = ivars.window.get() {
            crate::ui::set_new_tab_page_backdrop_active(
                page.view(),
                window.isKeyWindow() || window.isMainWindow(),
            );
        }
        if let (Some(root), Some(container)) = (
            ivars.window.get().and_then(|w| w.contentView()),
            ivars.container.get(),
        ) {
            root.addSubview_positioned_relativeTo(
                page.view(),
                objc2_app_kit::NSWindowOrderingMode::Above,
                Some(container),
            );
        }
        page
    }

    /// Adjusts the backdrop tint to the window's active state; stays translucent while inactive.
    pub(crate) fn set_new_tab_page_active(&self, active: bool) {
        for page in self.ivars().new_tab_pages.borrow().iter() {
            crate::ui::set_new_tab_page_backdrop_active(page.view(), active);
        }
    }

    /// `frame` is the page area below the toolbar; in Split View each page covers its tab's side.
    pub(crate) fn layout_new_tab_page(&self, frame: NSRect) {
        for page in self.ivars().new_tab_pages.borrow().iter() {
            let pane = self.split_frame(page.tab(), frame.size);
            let frame = pane.map_or(frame, |pane| {
                NSRect::new(
                    NSPoint::new(
                        frame.origin.x + pane.origin.x,
                        frame.origin.y + pane.origin.y,
                    ),
                    pane.size,
                )
            });
            if page.view().frame() != frame {
                page.view().setFrame(frame);
            }
        }
    }
}

/// Whether nothing is loaded in `tab` and nothing is on its way there.
fn is_empty(tab: &Tab) -> bool {
    let blank = |url: Option<&str>| url.is_none_or(crate::page_url::is_blank);
    if let Some(pending) = &tab.pending {
        return blank(Some(&pending.url));
    }
    let url = tab.web_view.url().and_then(|u| u.absoluteString());
    // A blank page a page opened stays itself: that page can still write into it.
    crate::page_url::opener(&tab.web_view).is_none()
        && blank(url.map(|u| u.to_string()).as_deref())
        && blank(crate::page_url::shown(&tab.web_view).as_deref())
        && blank(tab.restoring.as_ref().map(|r| r.url.as_str()))
}

/// How the pages a window has, given by the tab each is for, serve the tabs to show.
#[derive(Debug, Default, PartialEq, Eq)]
struct PagePlan {
    /// Pages (by index) that become another tab's.
    reuse: Vec<(TabId, usize)>,
    make: Vec<TabId>,
    /// Pages no longer needed, in ascending order.
    drop: Vec<usize>,
}

/// A shown tab keeps its page, or takes one whose tab is no longer empty, or, past `MAX_PAGES`,
/// the oldest one not shown. One unneeded page is kept for the next new tab.
fn plan_pages(owners: &[TabId], shown: &[TabId], empty: &[TabId]) -> PagePlan {
    let mut plan = PagePlan::default();
    let mut spare: Vec<usize> = (0..owners.len())
        .filter(|i| !empty.contains(&owners[*i]))
        .collect();
    let mut hidden: Vec<usize> = (0..owners.len())
        .filter(|i| empty.contains(&owners[*i]) && !shown.contains(&owners[*i]))
        .collect();
    for tab in shown.iter().filter(|tab| !owners.contains(tab)) {
        if !spare.is_empty() {
            plan.reuse.push((*tab, spare.remove(0)));
        } else if owners.len() + plan.make.len() >= MAX_PAGES && !hidden.is_empty() {
            plan.reuse.push((*tab, hidden.remove(0)));
        } else {
            plan.make.push(*tab);
        }
    }
    plan.drop = spare.split_off(spare.len().min(1));
    plan
}

/// Rebuilds the new tab page in every window after shortcuts change.
pub(crate) fn shortcuts_changed() {
    for controller in all_controllers() {
        controller.refresh_new_tab_page();
    }
}

/// Adding a shortcut, or editing `current` (its title and address). Focus starts in the name
/// when editing and in the address when adding.
fn shortcut_confirmation(current: Option<(&str, &str)>) -> crate::sheet::Confirmation {
    let (title, url) = current.unwrap_or_default();
    crate::sheet::Confirmation::new(
        crate::sheet::Kind::Plain,
        if current.is_some() {
            tr!("window-new-tab-page-edit-shortcut")
        } else {
            tr!("window-new-tab-page-add-shortcut")
        },
        tr!("window-new-tab-page-done"),
        tr!("window-new-tab-page-cancel"),
    )
    .field(
        tr!("window-new-tab-page-name"),
        title.to_owned(),
        tr!("window-new-tab-page-name"),
    )
    .field(
        tr!("window-new-tab-page-url"),
        url.to_owned(),
        tr!("window-new-tab-page-url"),
    )
    .focus_field(usize::from(current.is_none()))
}

#[cfg(test)]
mod tests {
    use super::{MAX_PAGES, PagePlan, plan_pages};
    use crate::window::TabId;

    fn ids(tags: &[isize]) -> Vec<TabId> {
        tags.iter().filter_map(|t| TabId::from_tag(*t)).collect()
    }

    fn plan(owners: &[isize], shown: &[isize], empty: &[isize]) -> PagePlan {
        plan_pages(&ids(owners), &ids(shown), &ids(empty))
    }

    #[test]
    fn both_split_sides_get_a_page_and_keep_it() {
        assert_eq!(plan(&[], &[1, 2], &[1, 2]).make, ids(&[1, 2]));
        assert_eq!(plan(&[1, 2], &[1, 2], &[1, 2]), PagePlan::default());
        assert_eq!(plan(&[1, 2], &[2, 1], &[1, 2]), PagePlan::default());
        // The other side, or another tab, is shown for a while.
        assert_eq!(plan(&[1, 2], &[], &[1, 2]), PagePlan::default());
    }

    #[test]
    fn a_page_whose_tab_loaded_something_serves_the_next_empty_tab() {
        let next = plan(&[1], &[2], &[2]);
        assert_eq!(next.reuse, vec![(ids(&[2])[0], 0)]);
        assert_eq!((next.make, next.drop), (vec![], vec![]));
        // One is kept for later, the rest go.
        assert_eq!(plan(&[1, 2, 3], &[], &[2]).drop, vec![2]);
    }

    #[test]
    fn pages_stay_within_the_limit() {
        let owners: Vec<isize> = (1..=4).collect();
        assert_eq!(owners.len(), MAX_PAGES);
        let next = plan(&owners, &[1, 5], &[1, 2, 3, 4, 5]);
        assert_eq!(next.reuse, vec![(ids(&[5])[0], 1)]);
        assert_eq!(next.make, vec![]);
    }

    #[test]
    fn shortcuts_start_in_the_address_when_added_and_the_name_when_edited() {
        let added = super::shortcut_confirmation(None);
        assert_eq!(added.fields().len(), 2);
        assert_eq!(added.focus_field, 1);
        let edited = super::shortcut_confirmation(Some(("Docs", "https://docs.example.com/")));
        assert_eq!(edited.fields()[1].text, "https://docs.example.com/");
        assert_eq!(edited.focus_field, 0);
    }
}
