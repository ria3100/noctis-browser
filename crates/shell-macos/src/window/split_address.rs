// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Splits the toolbar address bar in two during Split View.
//!
//! The focused tab's side gets the editable address bar; the other side gets a capsule
//! ([`PeerAddress`]) that only shows its URL and, when clicked, focuses that tab and moves the
//! address bar there. Each capsule is centered over its page assuming a 50:50 split (it does not
//! follow divider drags). Clicks outside a toolbar item's frame are not delivered, so during
//! Split View the capsules move into the full-width titlebar view (the close button's superview).
//! Each capsule gets its own back/forward/reload buttons, and the toolbar's are hidden
//! (the sidebar button stays).

use std::cell::{Cell, RefCell};

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSBox, NSEvent, NSFont, NSLayoutConstraint, NSLineBreakMode, NSResponder, NSStackView,
    NSTextField, NSView,
};
use objc2_foundation::{NSArray, NSObject, NSPoint, NSString};

use super::address_bar::{
    ADDRESS_BAR_HEIGHT, ADDRESS_BAR_MAX_WIDTH, ADDRESS_BAR_MIN_WIDTH, ADDRESS_BAR_PADDING,
};
use super::registry::controller_for_view;
use super::toolbar::toolbar_symbol;
use super::toolbar_button::{TOOLBAR_BUTTON_SIZE, toolbar_button};
use super::{TabId, WindowController};
use crate::cocoa::WebViewExt;
use crate::ui::icon_button::IconButton;
use crate::ui::tokens::{color, spacing, text};
use crate::ui::{OverflowView, is_same_object};

/// Gap between the per-pane buttons and the capsule; `PANE_BUTTON_SPACING` is between buttons.
const PANE_BUTTONS_GAP: f64 = spacing::SMALL;
const PANE_BUTTON_SPACING: f64 = spacing::TIGHT;

const PANE_BUTTONS_WIDTH: f64 = TOOLBAR_BUTTON_SIZE * 3.0 + PANE_BUTTON_SPACING * 2.0;

/// Between the capsule and the page edges in Split View.
const SPLIT_ADDRESS_INSET: f64 = spacing::LARGE;

/// Between the capsule and the toolbar buttons on either side.
const SPLIT_ADDRESS_BUTTON_MARGIN: f64 = spacing::MEDIUM;

/// Reserved on the right when the trailing button position is unknown (no chat button).
const TOOLBAR_TRAILING_RESERVE: f64 = 60.0;

const SPLIT_ADDRESS_MIN_WIDTH: f64 = 120.0;

define_class!(
    /// Shows the URL of the unfocused tab in Split View; clicking it focuses that tab.
    #[unsafe(super(NSBox, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisPeerAddress"]
    pub(crate) struct PeerAddress;

    impl PeerAddress {
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> Option<Retained<NSView>> {
            // Treat a hit anywhere, including the label, as a hit on the capsule.
            // SAFETY: Calls NSView's method of the same name.
            let hit: Option<Retained<NSView>> = unsafe { msg_send![super(self), hitTest: point] };
            hit.map(|_| Retained::into_super(Retained::into_super(self.retain())))
        }

        /// Switch on the first click even when the window is inactive.
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        /// Lives in the titlebar, so clicks must not drag the window.
        #[unsafe(method(mouseDownCanMoveWindow))]
        fn mouse_down_can_move_window(&self) -> bool {
            false
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {
            if let Some(controller) = controller_for_view(self) {
                controller.focus_split_partner_address();
            }
        }
    }
);

impl PeerAddress {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        // SAFETY: Calls NSBox's init.
        unsafe { msg_send![Self::alloc(mtm), init] }
    }
}

pub(crate) struct AddressHolder {
    pub(crate) view: Retained<OverflowView>,
    peer: Retained<PeerAddress>,
    peer_label: Retained<NSTextField>,
    panes: [PaneButtons; 2],
    /// Constraints of the current layout and the layout itself (`None` until first arranged).
    constraints: RefCell<Vec<Retained<NSLayoutConstraint>>>,
    state: Cell<Option<Layout>>,
}

struct PaneButtons {
    stack: Retained<NSView>,
    kind: PaneKind,
}

enum PaneKind {
    AppKit {
        back: Retained<IconButton>,
        forward: Retained<IconButton>,
        reload: Retained<IconButton>,
    },
    Swift(super::toolbar_swift::PaneRow),
}

/// Button tags are `side (0 or 1) × 3 + action`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PaneAction {
    Back,
    Forward,
    ReloadOrStop,
}

impl PaneAction {
    const ALL: [Self; 3] = [Self::Back, Self::Forward, Self::ReloadOrStop];

    fn tag(self, side: usize) -> isize {
        let index = Self::ALL.iter().position(|a| *a == self).unwrap_or(0);
        isize::try_from(side * 3 + index).unwrap_or(0)
    }

    fn from_tag(tag: isize) -> Option<(usize, Self)> {
        let tag = usize::try_from(tag).ok()?;
        Some((tag / 3, *Self::ALL.get(tag % 3)?)).filter(|(side, _)| *side < 2)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Layout {
    Single,
    /// Whether the address bar is on the left, capsule centers (window x), and capsule width.
    Split {
        address_left: bool,
        left_x: f64,
        right_x: f64,
        width: f64,
    },
}

impl WindowController {
    /// Builds the toolbar item content holding `address_box`; width constraints go on the container.
    pub(super) fn make_address_holder(&self, address_box: &NSBox) -> AddressHolder {
        let mtm = self.mtm();
        let view = OverflowView::new(mtm);
        view.addSubview(address_box);
        let peer = PeerAddress::new(mtm);
        self.style_address_plate(&peer);
        peer.setHidden(true);
        let content = NSView::new(mtm);
        peer.setContentView(Some(&content));
        let peer_label = super::address_bar::HostElidingLabel::label(mtm);
        peer_label.setFont(Some(&NSFont::systemFontOfSize(text::body())));
        peer_label.setTextColor(Some(&color::secondary_text()));
        peer_label.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        peer_label.setTranslatesAutoresizingMaskIntoConstraints(false);
        content.addSubview(&peer_label);
        view.addSubview(&peer);
        let width = view.widthAnchor();
        let preferred = width.constraintEqualToConstant(ADDRESS_BAR_MAX_WIDTH);
        // The plate has no intrinsic size, so grow to the max width when space allows.
        preferred.setPriority(250.0);
        for constraint in [
            width.constraintGreaterThanOrEqualToConstant(ADDRESS_BAR_MIN_WIDTH),
            width.constraintLessThanOrEqualToConstant(ADDRESS_BAR_MAX_WIDTH),
            preferred,
            peer.heightAnchor()
                .constraintEqualToConstant(ADDRESS_BAR_HEIGHT),
            peer_label
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&content.leadingAnchor(), ADDRESS_BAR_PADDING),
            peer_label
                .trailingAnchor()
                .constraintLessThanOrEqualToAnchor_constant(
                    &content.trailingAnchor(),
                    -ADDRESS_BAR_PADDING,
                ),
            peer_label
                .centerYAnchor()
                .constraintEqualToAnchor(&content.centerYAnchor()),
        ] {
            constraint.setActive(true);
        }
        let holder = AddressHolder {
            view,
            peer,
            peer_label,
            panes: [self.make_pane_buttons(0), self.make_pane_buttons(1)],
            constraints: RefCell::new(Vec::new()),
            state: Cell::new(None),
        };
        arrange_address_holder(&holder, address_box, Layout::Single, None);
        holder
    }

    fn make_pane_buttons(&self, side: usize) -> PaneButtons {
        if let Some((stack, row)) = self.make_swift_pane_row(side) {
            stack.setHidden(true);
            return PaneButtons {
                stack,
                kind: PaneKind::Swift(row),
            };
        }
        let mtm = self.mtm();
        let button = |action: PaneAction, id: &str, symbol: &str, label: &str| {
            let image = toolbar_symbol(symbol, label);
            let button = toolbar_button(
                mtm,
                id,
                image.as_deref(),
                label,
                self,
                sel!(splitPaneNavigation:),
            );
            button.setTag(action.tag(side));
            button
        };
        let back = button(
            PaneAction::Back,
            "noctis.split.back",
            "chevron.left",
            &tr!("window-back"),
        );
        let forward = button(
            PaneAction::Forward,
            "noctis.split.forward",
            "chevron.right",
            &tr!("window-forward"),
        );
        let reload = button(
            PaneAction::ReloadOrStop,
            "noctis.split.reload",
            "arrow.clockwise",
            &tr!("window-reload"),
        );
        let views: [&NSView; 3] = [&back, &forward, &reload];
        let stack = NSStackView::stackViewWithViews(&NSArray::from_slice(&views), mtm);
        stack.setSpacing(PANE_BUTTON_SPACING);
        stack.setTranslatesAutoresizingMaskIntoConstraints(false);
        stack.setHidden(true);
        PaneButtons {
            stack: Retained::into_super(stack),
            kind: PaneKind::AppKit {
                back,
                forward,
                reload,
            },
        }
    }

    fn split_side_web_view(&self, side: usize) -> Option<Retained<objc2_web_kit::WKWebView>> {
        let (left, right) = self.ivars().split.get()?;
        let id = if side == 0 { left } else { right };
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.id == id)
            .map(|t| t.web_view.clone())
    }

    pub(crate) fn split_pane_navigation(&self, tag: isize) {
        let Some((side, action)) = PaneAction::from_tag(tag) else {
            return;
        };
        let Some(web_view) = self.split_side_web_view(side) else {
            return;
        };
        match action {
            PaneAction::Back => web_view.go_back(),
            PaneAction::Forward => web_view.go_forward(),
            PaneAction::ReloadOrStop if web_view.is_loading() => web_view.stop_loading(),
            PaneAction::ReloadOrStop => web_view.reload_page(),
        }
    }

    /// Syncs per-page buttons with history and loading state; hides the toolbar's
    /// back/forward/reload during Split View.
    fn refresh_pane_buttons(&self, holder: &AddressHolder, split: bool) {
        if self.set_swift_navigation_split(split) {
        } else if let Some(stack) = self.ivars().navigation_stack.get() {
            // The first item is the sidebar button, which stays.
            for button in stack.arrangedSubviews().iter().skip(1) {
                button.setHidden(split);
            }
        }
        if !split {
            return;
        }
        for (side, pane) in holder.panes.iter().enumerate() {
            let Some(web_view) = self.split_side_web_view(side) else {
                continue;
            };
            let PaneKind::AppKit {
                back,
                forward,
                reload,
            } = &pane.kind
            else {
                if let PaneKind::Swift(row) = &pane.kind {
                    row.refresh(side, &web_view);
                }
                continue;
            };
            back.setEnabled(web_view.can_go_back());
            forward.setEnabled(web_view.can_go_forward());
            let (symbol, label) = if web_view.is_loading() {
                ("xmark", tr!("window-stop-loading"))
            } else {
                ("arrow.clockwise", tr!("window-reload"))
            };
            reload.setImage(toolbar_symbol(symbol, &label).as_deref());
            reload.setToolTip(Some(&NSString::from_str(&label)));
        }
    }

    pub(crate) fn refresh_split_address(&self) {
        let Some(holder) = self.ivars().address_holder.get() else {
            return;
        };
        let Some(address_box) = self.ivars().address_box.get() else {
            return;
        };
        let active = self.active_tab();
        let split = self.ivars().split.get().zip(self.split_partner());
        let titlebar = self.titlebar_view();
        let layout = match (split, self.split_address_geometry(), &titlebar) {
            (Some(((left, _), _)), Some((left_x, right_x, width)), Some(_)) => Layout::Split {
                address_left: active == Some(left),
                left_x,
                right_x,
                width,
            },
            _ => Layout::Single,
        };
        if let Some((_, partner)) = split {
            let url = self.tab_url(partner).unwrap_or_default();
            holder
                .peer_label
                .setStringValue(&NSString::from_str(&crate::ui::display_text(&url)));
            holder
                .peer
                .setToolTip(Some(&NSString::from_str(&crate::ui::display_text(&url))));
        }
        self.refresh_pane_buttons(holder, matches!(layout, Layout::Split { .. }));
        let titlebar = titlebar.as_ref().map(|(view, close)| (&**view, &**close));
        arrange_address_holder(holder, address_box, layout, titlebar);
    }

    /// The full-width titlebar view (the close button's superview) and the close button, which is
    /// vertically centered in the toolbar row and used to align the capsules.
    fn titlebar_view(&self) -> Option<(Retained<NSView>, Retained<NSView>)> {
        let window = self.ivars().window.get()?;
        let close = window.standardWindowButton(objc2_app_kit::NSWindowButton::CloseButton)?;
        // SAFETY: Only reads the superview, retained for constraints and placement.
        let titlebar = unsafe { close.superview() }?;
        Some((titlebar, Retained::into_super(Retained::into_super(close))))
    }

    /// Page centers (window x) assuming a 50:50 split, and the capsule width.
    fn split_address_geometry(&self) -> Option<(f64, f64, f64)> {
        let window = self.ivars().window.get()?;
        let page = self.page_area();
        let pane_width = (page.size.width - super::split::SPLIT_GAP) / 2.0;
        // Center buttons plus capsule over the page, so the capsule center shifts right by half
        // the buttons' width.
        let buttons = PANE_BUTTONS_WIDTH + PANE_BUTTONS_GAP;
        let left = page.origin.x + f64::midpoint(pane_width, buttons);
        let right = page.origin.x + page.size.width - (pane_width - buttons) / 2.0;
        // Shrink the width around the same center if it would overlap the toolbar buttons.
        let (start, end) = self.toolbar_free_range(window.frame().size.width);
        let width = (pane_width - SPLIT_ADDRESS_INSET * 2.0 - buttons)
            .min((left - start - buttons) * 2.0)
            .min((end - right) * 2.0)
            .clamp(SPLIT_ADDRESS_MIN_WIDTH, ADDRESS_BAR_MAX_WIDTH);
        Some((left, right, width))
    }

    /// The free x range in window coordinates between the toolbar's leading and trailing buttons.
    fn toolbar_free_range(&self, window_width: f64) -> (f64, f64) {
        let edges = |view: &NSView| {
            let frame = view.convertRect_toView(view.bounds(), None);
            (frame.origin.x, frame.origin.x + frame.size.width)
        };
        let (navigation, chat): (Option<Retained<NSView>>, Option<Retained<NSView>>) = match self
            .swift_toolbar_edges()
        {
            Some((navigation, chat)) => (Some(navigation), chat),
            None => (
                self.ivars()
                    .navigation_stack
                    .get()
                    .map(|stack| Retained::into_super(stack.clone())),
                self.ivars().chat_button.get().map(|button| {
                    Retained::into_super(Retained::into_super(Retained::into_super(button.clone())))
                }),
            ),
        };
        // During Split View only the sidebar button remains on the left.
        let start = navigation.map_or(0.0, |view| edges(&view).0 + TOOLBAR_BUTTON_SIZE);
        let end = chat
            .filter(|view| view.window().is_some())
            .map_or(window_width - TOOLBAR_TRAILING_RESERVE, |view| {
                edges(&view).0
            });
        (
            start + SPLIT_ADDRESS_BUTTON_MARGIN,
            end - SPLIT_ADDRESS_BUTTON_MARGIN,
        )
    }

    fn tab_url(&self, id: TabId) -> Option<String> {
        let tabs = self.ivars().tabs.borrow();
        let tab = tabs.iter().find(|t| t.id == id)?;
        let url = match &tab.pending {
            Some(pending) if pending.url == "about:blank" => return None,
            Some(pending) => pending.url.clone(),
            None => crate::page_url::address(&tab.web_view),
        };
        (!url.is_empty()).then_some(url)
    }

    /// The other capsule was clicked: focus that tab and its address bar.
    fn focus_split_partner_address(&self) {
        let Some(partner) = self.split_partner() else {
            return;
        };
        let web_view = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.id == partner)
            .map(|t| t.web_view.clone());
        if let Some(web_view) = web_view {
            // Abort editing first, or the field keeps the old tab's URL instead of switching.
            if let Some(field) = self.ivars().address_bar.get() {
                field.abortEditing();
            }
            self.focus_split_web_view(&web_view);
            self.select_address_bar();
        }
    }
}

/// Applies `layout` unless already applied. In Split View the capsules move into `titlebar`;
/// otherwise the address bar returns to its container.
fn arrange_address_holder(
    holder: &AddressHolder,
    address_box: &NSBox,
    layout: Layout,
    titlebar: Option<(&NSView, &NSView)>,
) {
    if holder.state.get() == Some(layout) {
        return;
    }
    holder.state.set(Some(layout));
    let old: Vec<_> = holder.constraints.borrow_mut().drain(..).collect();
    for constraint in old {
        constraint.setActive(false);
    }
    let view = &holder.view;
    let peer = &holder.peer;
    // Reparent if needed; reparenting drops constraints to the old parent.
    let move_to = |child: &NSView, parent: &NSView| {
        // SAFETY: Only reads the superview.
        let current = unsafe { child.superview() };
        if !current.is_some_and(|c| is_same_object(&*c, parent)) {
            parent.addSubview(child);
        }
    };
    let split = match (layout, titlebar) {
        (
            Layout::Split {
                address_left,
                left_x,
                right_x,
                width,
            },
            Some(titlebar),
        ) => Some((address_left, left_x, right_x, width, titlebar.0, titlebar.1)),
        _ => None,
    };
    let constraints = if let Some((address_left, left_x, right_x, width, titlebar, close)) = split {
        move_to(address_box, titlebar);
        move_to(peer, titlebar);
        for pane in &holder.panes {
            move_to(&pane.stack, titlebar);
        }
        let (left, right): (&NSView, &NSView) = if address_left {
            (address_box, peer)
        } else {
            (peer, address_box)
        };
        vec![
            left.centerXAnchor()
                .constraintEqualToAnchor_constant(&titlebar.leadingAnchor(), left_x),
            right
                .centerXAnchor()
                .constraintEqualToAnchor_constant(&titlebar.leadingAnchor(), right_x),
            left.widthAnchor().constraintEqualToConstant(width),
            right.widthAnchor().constraintEqualToConstant(width),
            // Align vertically with the close button; toolbar items live under a different parent and may not be constrainable.
            left.centerYAnchor()
                .constraintEqualToAnchor(&close.centerYAnchor()),
            right
                .centerYAnchor()
                .constraintEqualToAnchor(&close.centerYAnchor()),
            // Per-page buttons sit just left of each capsule.
            holder.panes[0]
                .stack
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&left.leadingAnchor(), -PANE_BUTTONS_GAP),
            holder.panes[1]
                .stack
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&right.leadingAnchor(), -PANE_BUTTONS_GAP),
            holder.panes[0]
                .stack
                .centerYAnchor()
                .constraintEqualToAnchor(&close.centerYAnchor()),
            holder.panes[1]
                .stack
                .centerYAnchor()
                .constraintEqualToAnchor(&close.centerYAnchor()),
        ]
    } else {
        move_to(address_box, view);
        vec![
            address_box
                .leadingAnchor()
                .constraintEqualToAnchor(&view.leadingAnchor()),
            address_box
                .trailingAnchor()
                .constraintEqualToAnchor(&view.trailingAnchor()),
            address_box
                .centerYAnchor()
                .constraintEqualToAnchor(&view.centerYAnchor()),
        ]
    };
    peer.setHidden(split.is_none());
    for pane in &holder.panes {
        pane.stack.setHidden(split.is_none());
    }
    // Record before activating: activation triggers layout, which may re-enter with another layout.
    // If that happens, stop; the nested call already replaced the recorded constraints with its own.
    holder.constraints.borrow_mut().clone_from(&constraints);
    for constraint in &constraints {
        if holder.state.get() != Some(layout) {
            break;
        }
        constraint.setActive(true);
    }
}
