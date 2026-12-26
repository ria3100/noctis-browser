// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Split View: two paired tabs shown side by side while either is active; the clicked one is
//! active. A window can have any number of pairs.
//! Sidebar: `split_sidebar.rs`; address bar: `split_address.rs`.

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAccessibility, NSAccessibilitySplitterRole, NSCursor, NSEvent, NSMenu, NSResponder, NSView,
    NSWindowOrderingMode,
};
use objc2_foundation::{NSObject, NSPoint, NSRect, NSSize, NSString};
use objc2_web_kit::WKWebView;

use noctis_core::split_pairs::DEFAULT_RATIO;

use super::layout::PAGE_MARGIN;
use super::{AddressText, TabId, WindowController, controller_for_view, save_all_sessions};
use crate::cocoa::menu_item;
use crate::ui::tokens::radius;
use crate::ui::{is_same_object, round_corners};

pub(super) const SPLIT_GAP: f64 = PAGE_MARGIN;

const MIN_PANE_WIDTH: f64 = 200.0;

/// The divider snaps to the center within this distance.
const SNAP_DISTANCE: f64 = 20.0;

/// Movement after mouse down beyond which it counts as a drag, so small jitter on click doesn't resize.
const DRAG_THRESHOLD: f64 = 3.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum SplitDrag {
    #[default]
    Idle,
    Pressed(f64),
    Dragging,
    /// Reset to 50:50 by double-click; drags are ignored until mouse up.
    Reset,
}

/// Hit area of the divider, a little wider than the gap.
const DIVIDER_GRAB_WIDTH: f64 = SPLIT_GAP + 4.0;

define_class!(
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisSplitDivider"]
    struct SplitDivider;

    impl SplitDivider {
        #[unsafe(method(resetCursorRects))]
        fn reset_cursor_rects(&self) {
            self.addCursorRect_cursor(self.bounds(), &NSCursor::columnResizeCursor());
        }

        /// Double-click resets to 50:50 and ignores the drag until mouse up.
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            if let Some(app) = controller_for_view(self) {
                if event.clickCount() >= 2 {
                    app.ivars().split_drag.set(SplitDrag::Reset);
                    app.reset_split_ratio();
                } else {
                    app.ivars().split_drag.set(SplitDrag::Pressed(event.locationInWindow().x));
                }
            }
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            if let Some(app) = controller_for_view(self) {
                app.drag_split_divider(event);
            }
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            if let Some(app) = controller_for_view(self) {
                if app.ivars().split_drag.get() == SplitDrag::Dragging {
                    app.drag_split_divider(event);
                }
                app.ivars().split_drag.set(SplitDrag::Idle);
                save_all_sessions();
            }
        }
    }
);

/// Left pane fraction for a divider at `x` from the left edge, snapping to the center.
fn ratio_for(x: f64, width: f64) -> f64 {
    let usable = width - SPLIT_GAP;
    if usable <= MIN_PANE_WIDTH * 2.0 {
        return DEFAULT_RATIO;
    }
    let left = (x - SPLIT_GAP / 2.0).clamp(MIN_PANE_WIDTH, usable - MIN_PANE_WIDTH);
    if (left - usable / 2.0).abs() <= SNAP_DISTANCE {
        DEFAULT_RATIO
    } else {
        left / usable
    }
}

/// Left pane width, keeping both panes at least `MIN_PANE_WIDTH`.
fn left_width(ratio: f64, width: f64) -> f64 {
    let usable = width - SPLIT_GAP;
    if usable <= MIN_PANE_WIDTH * 2.0 {
        return (usable / 2.0).floor();
    }
    (usable * ratio)
        .round()
        .clamp(MIN_PANE_WIDTH, usable - MIN_PANE_WIDTH)
}

/// Rounds the tab's corners while split. The web view's container is rounded so the
/// Web Inspector also fits inside.
fn set_corner_radius(web_view: &WKWebView, rounded: bool) {
    let Some(host) = super::tabs::tab_host(web_view) else {
        return;
    };
    if rounded {
        round_corners(&host, radius::PANEL);
    } else if let Some(layer) = host.layer() {
        // SAFETY: Sets the CALayer's cornerRadius (CGFloat) to 0.
        unsafe {
            let _: () = msg_send![&*layer, setCornerRadius: 0.0_f64];
        }
    }
}

impl WindowController {
    /// The tab shown beside the active one.
    pub(crate) fn split_partner(&self) -> Option<TabId> {
        self.split_partner_of(self.active_tab()?)
    }

    pub(super) fn split_partner_of(&self, id: TabId) -> Option<TabId> {
        self.ivars().splits.borrow().of(id)?.partner(id)
    }

    /// The left and right tab of each pair.
    pub(super) fn split_sides(&self) -> Vec<(TabId, TabId)> {
        let splits = self.ivars().splits.borrow();
        splits.all().iter().map(|p| (p.left, p.right)).collect()
    }

    /// The left and right tab on screen in Split View.
    pub(super) fn shown_split(&self) -> Option<(TabId, TabId)> {
        let pair = self.ivars().splits.borrow().of(self.active_tab()?)?;
        Some((pair.left, pair.right))
    }

    /// The left tab of the pair `id` is in, else `id`.
    pub(super) fn split_lead(&self, id: TabId) -> TabId {
        self.ivars().splits.borrow().of(id).map_or(id, |p| p.left)
    }

    /// Split View pairs only tabs of the same space: the sidebar shows them as one group.
    pub(crate) fn can_pair(&self, a: TabId, b: TabId) -> bool {
        let tabs = self.ivars().tabs.borrow();
        let space = |id: TabId| tabs.iter().find(|t| t.id == id).map(|t| t.scope.clone());
        a != b && space(a).is_some_and(|s| Some(s) == space(b))
    }

    pub(crate) fn split_with(&self, id: TabId) {
        let Some(active) = self.active_tab() else {
            return;
        };
        if !self.can_pair(active, id) {
            return;
        }
        self.ivars().splits.borrow_mut().join(active, id);
        self.activate_tab(active);
    }

    /// Ends the pair `id` is in, showing the active tab alone if it was in it.
    pub(crate) fn unsplit(&self, id: TabId) {
        let shown = self.shown_split();
        if !self.ivars().splits.borrow_mut().dissolve(id) {
            return;
        }
        match self.active_tab() {
            Some(active) if shown.is_some_and(|(left, right)| id == left || id == right) => {
                self.activate_tab(active);
                self.layout_content();
            }
            _ => {
                self.refresh_tab_list();
                save_all_sessions();
            }
        }
    }

    /// Ends the active tab's pair, or opens a new tab to the right of the active tab and pairs them.
    pub(crate) fn toggle_split_view(&self) {
        if let Some(active) = self.active_tab()
            && self.split_partner().is_some()
        {
            self.unsplit(active);
            return;
        }
        if self.split_new_tab().is_some() {
            self.select_address_bar();
        }
    }

    /// Opens `url` in a new tab paired to the right of the active tab, ending the pair it was in.
    pub(crate) fn split_with_url(&self, url: &url::Url) {
        if let Some(web_view) = self.split_new_tab() {
            crate::webkit::load_for_user(&web_view, url);
        }
    }

    /// Opens a blank tab to the right of the active tab and pairs them, focusing the new one.
    fn split_new_tab(&self) -> Option<Retained<WKWebView>> {
        let left = self.active_tab()?;
        let scope = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.id == left)
            .map(|t| t.scope.clone())?;
        let configuration = self.configuration_for(&scope);
        let web_view = self.insert_tab_after_active(
            scope,
            &configuration,
            super::tabs::Activation::Background,
        );
        let right = self.tab_of(&web_view)?;
        self.ivars().splits.borrow_mut().join(left, right);
        self.activate_tab(right);
        Some(web_view)
    }

    pub(crate) fn focus_split_web_view(&self, web_view: &WKWebView) {
        let id = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| is_same_object(&*t.web_view, web_view))
            .map(|t| t.id);
        let Some(id) = id else { return };
        if self.split_partner() != Some(id) {
            return;
        }
        let previous = self.active_tab();
        self.ivars().tabs.borrow_mut().select(id);
        // Both panes stay shown; record the switch for tab sleep, ⌃⇥ order and extensions.
        if let Some(previous) = previous {
            self.touch_tab(previous);
        }
        self.touch_tab(id);
        self.notify_extension_tab_activated(id, previous);
        self.refresh_extension_buttons();
        self.refresh_tab_list();
        self.refresh_active_tab_info(AddressText::Replace);
        self.layout_content();
    }

    pub(super) fn forget_split_tab(&self, id: TabId) {
        self.ivars().splits.borrow_mut().dissolve(id);
    }

    /// Frame of tab `id`'s web view within the page area in Split View; `None` for unpaired tabs.
    pub(super) fn split_frame(&self, id: TabId, size: NSSize) -> Option<NSRect> {
        let pair = self.ivars().splits.borrow().of(id)?;
        let left_w = left_width(pair.ratio, size.width);
        let right_w = size.width - SPLIT_GAP - left_w;
        let pane = |x: f64, w: f64| {
            Some(NSRect::new(
                NSPoint::new(x, 0.0),
                NSSize::new(w, size.height),
            ))
        };
        if id == pair.left {
            pane(0.0, left_w)
        } else {
            pane(size.width - right_w, right_w)
        }
    }

    pub(super) fn layout_split(&self, page: NSRect) {
        self.apply_split_corners();
        self.layout_split_divider(page);
        // Keep the address bar halves in step with the ratio.
        self.refresh_split_address();
    }

    /// The left tab's share of the width in the pair `id` is in.
    pub(crate) fn set_split_ratio(&self, id: TabId, ratio: f64) {
        self.ivars()
            .splits
            .borrow_mut()
            .set_ratio(id, ratio.clamp(0.05, 0.95));
    }

    fn set_shown_split_ratio(&self, ratio: f64) {
        if let Some(active) = self.active_tab() {
            self.set_split_ratio(active, ratio);
        }
        self.layout_content();
    }

    fn drag_split_divider(&self, event: &NSEvent) {
        let Some(container) = self.ivars().container.get() else {
            return;
        };
        let location = event.locationInWindow();
        match self.ivars().split_drag.get() {
            SplitDrag::Dragging => {}
            SplitDrag::Pressed(start) if (location.x - start).abs() >= DRAG_THRESHOLD => {
                self.ivars().split_drag.set(SplitDrag::Dragging);
            }
            _ => return,
        }
        let point = container.convertPoint_fromView(location, None);
        let width = container.frame().size.width;
        self.set_shown_split_ratio(ratio_for(point.x, width));
    }

    fn reset_split_ratio(&self) {
        self.set_shown_split_ratio(DEFAULT_RATIO);
        save_all_sessions();
    }

    fn layout_split_divider(&self, page: NSRect) {
        let pair = self
            .active_tab()
            .and_then(|active| self.ivars().splits.borrow().of(active));
        let shown = pair.is_some();
        let divider = match self.ivars().split_divider.get() {
            Some(divider) => divider,
            None if !shown => return,
            None => {
                let Some(container) = self.ivars().container.get() else {
                    return;
                };
                // SAFETY: Only reads the container's superview (the window's content view).
                let Some(root) = (unsafe { container.superview() }) else {
                    return;
                };
                // SAFETY: SplitDivider is an NSView subclass that is usable after init.
                let divider: Retained<SplitDivider> =
                    unsafe { msg_send![SplitDivider::alloc(self.mtm()), init] };
                divider.setAccessibilityElement(true);
                // SAFETY: Reads a constant defined by AppKit.
                divider.setAccessibilityRole(Some(unsafe { NSAccessibilitySplitterRole }));
                divider
                    .setAccessibilityLabel(Some(&NSString::from_str(&tr!("window-split-divider"))));
                let divider: Retained<NSView> = Retained::into_super(divider);
                root.addSubview_positioned_relativeTo(
                    &divider,
                    NSWindowOrderingMode::Above,
                    Some(container),
                );
                let _ = self.ivars().split_divider.set(divider);
                let Some(divider) = self.ivars().split_divider.get() else {
                    return;
                };
                divider
            }
        };
        divider.setHidden(!shown);
        if let Some(pair) = pair {
            let left_w = left_width(pair.ratio, page.size.width);
            let center = page.origin.x + left_w + SPLIT_GAP / 2.0;
            divider.setFrame(NSRect::new(
                NSPoint::new(center - DIVIDER_GRAB_WIDTH / 2.0, page.origin.y),
                NSSize::new(DIVIDER_GRAB_WIDTH, page.size.height),
            ));
            if let Some(window) = divider.window() {
                window.invalidateCursorRectsForView(divider);
            }
        }
    }

    fn apply_split_corners(&self) {
        for tab in self.ivars().tabs.borrow().iter() {
            let split = self.split_partner_of(tab.id).is_some();
            set_corner_radius(&tab.web_view, split);
        }
    }

    pub(super) fn tab_context_menu(&self, id: TabId) -> Retained<NSMenu> {
        let mtm = self.mtm();
        let menu = NSMenu::new(mtm);
        self.add_tab_page_items(&menu, id);
        let active = self.active_tab();
        if self.split_partner_of(id).is_some() {
            let item = menu_item(
                mtm,
                &tr!("menu-exit-split-view"),
                Some(objc2::sel!(unsplitTabs:)),
                "",
            );
            crate::cocoa::TargetAction::set_target_action(&*item, self, objc2::sel!(unsplitTabs:));
            item.setTag(id.tag());
            menu.addItem(&item);
        } else if active == Some(id) {
            let item = menu_item(mtm, &tr!("menu-split-view"), None, "");
            crate::cocoa::TargetAction::set_target_action(
                &*item,
                self,
                objc2::sel!(toggleSplitView:),
            );
            menu.addItem(&item);
        } else if active.is_some_and(|active| self.can_pair(active, id)) {
            let item = menu_item(mtm, &tr!("window-split-with-current"), None, "");
            crate::cocoa::TargetAction::set_target_action(&*item, self, objc2::sel!(splitWithTab:));
            item.setTag(id.tag());
            menu.addItem(&item);
        }
        menu.addItem(&objc2_app_kit::NSMenuItem::separatorItem(mtm));
        self.add_tab_group_items(&menu, id);
        let sleep = menu_item(mtm, &tr!("window-sleep-tab"), None, "");
        crate::cocoa::TargetAction::set_target_action(&*sleep, self, objc2::sel!(sleepTab:));
        sleep.setTag(id.tag());
        sleep.setEnabled(self.can_sleep_tab(id));
        menu.setAutoenablesItems(false);
        menu.addItem(&sleep);
        menu.addItem(&objc2_app_kit::NSMenuItem::separatorItem(mtm));
        let item = menu_item(mtm, &tr!("menu-close-tab"), None, "");
        crate::cocoa::TargetAction::set_target_action(&*item, self, objc2::sel!(closeTabMenuItem:));
        item.setTag(id.tag());
        menu.addItem(&item);
        menu
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snaps_to_center() {
        let width = 1000.0 + SPLIT_GAP;
        // Within 20pt of the center snaps to 50:50; farther does not.
        assert!((ratio_for(500.0 + SPLIT_GAP / 2.0 + 19.0, width) - 0.5).abs() < f64::EPSILON);
        assert!((ratio_for(500.0 + SPLIT_GAP / 2.0 - 19.0, width) - 0.5).abs() < f64::EPSILON);
        assert!((ratio_for(500.0 + SPLIT_GAP / 2.0 + 25.0, width) - 0.525).abs() < 1e-9);
        assert!((ratio_for(700.0 + SPLIT_GAP / 2.0, width) - 0.7).abs() < 1e-9);
    }

    #[test]
    fn keeps_minimum_width() {
        let width = 1000.0 + SPLIT_GAP;
        assert!((left_width(ratio_for(0.0, width), width) - MIN_PANE_WIDTH).abs() < f64::EPSILON);
        assert!((left_width(0.99, width) - (1000.0 - MIN_PANE_WIDTH)).abs() < f64::EPSILON);
    }
}
