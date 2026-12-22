// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The New Tab rows: one below each listed space's last row, smaller than a tab row, and one at
//! the top of a private window's sidebar, sized like a tab row.

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::{
    NSAccessibility, NSAccessibilityButtonRole, NSBox, NSBoxType, NSColor, NSEvent, NSFont,
    NSImageScaling, NSImageView, NSLayoutConstraintOrientation, NSLayoutGuide, NSLineBreakMode,
    NSMenu, NSResponder, NSTextField, NSTitlePosition, NSView,
};
use objc2_foundation::{NSObject, NSPoint, NSSize, NSString};

use super::sidebar::{
    FAVICON_SIZE, ROW_TITLE_GAP, TAB_ICON_LEADING, TAB_ROW_CORNER_RADIUS, TAB_ROW_HEIGHT,
    row_title_font,
};
use super::sidebar_hover::{pointer_over, row_fill, track_hover};
use super::{WindowController, controller_for_view};
use crate::space::{self, SpaceId};
use crate::ui::symbol_image;

/// Height of a space's New Tab row, lower than a tab row.
const SPACE_ROW_HEIGHT: f64 = 24.0;
/// Between "+" and the text of a space's New Tab row.
const CENTERED_GAP: f64 = 4.0;
/// The least room between the row's edges and its "+" and text.
const ROW_TEXT_INSET: f64 = 8.0;

define_class!(
    /// Opens a new tab in its space (or, without one, in the current space) when clicked.
    #[unsafe(super(NSBox, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisNewTabRowView"]
    #[ivars = RefCell<Option<SpaceId>>]
    pub(crate) struct NewTabRowView;

    impl NewTabRowView {
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> Option<Retained<NSView>> {
            // SAFETY: Calls the superclass hitTest: with the same argument; it returns a view or nil.
            let hit: Option<Retained<NSView>> = unsafe { msg_send![super(self), hitTest: point] };
            hit.map(|_| Retained::into_super(Retained::into_super(self.retain())))
        }

        // mouseUp: is not delivered unless mouseDown: is handled.
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {}

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _event: &NSEvent) {
            if pointer_over(self)
                && let Some(app) = controller_for_view(self)
            {
                app.new_tab_row_pressed(self);
            }
        }

        #[unsafe(method(accessibilityPerformPress))]
        fn accessibility_perform_press(&self) -> bool {
            let app = controller_for_view(self);
            if let Some(app) = &app {
                app.new_tab_row_pressed(self);
            }
            app.is_some()
        }

        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, _event: &NSEvent) {
            if let Some(app) = controller_for_view(self) {
                app.refresh_sidebar_hover();
            }
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            if let Some(app) = controller_for_view(self) {
                app.refresh_sidebar_hover();
            }
        }

        /// The menu of the empty part of the list, acting on this row's space.
        #[unsafe(method_id(menuForEvent:))]
        fn menu_for_event(&self, _event: &NSEvent) -> Option<Retained<NSMenu>> {
            let space = self.ivars().borrow().clone();
            controller_for_view(self).map(|app| app.new_tab_row_menu(space.as_ref()))
        }

        #[unsafe(method(didCloseMenu:withEvent:))]
        fn did_close_menu(&self, _menu: &NSMenu, _event: Option<&NSEvent>) {
            if let Some(app) = controller_for_view(self) {
                app.refresh_sidebar_hover();
            }
        }
    }
);

pub(crate) struct NewTabRow {
    /// `None` for a private window's row.
    pub(crate) space: Option<SpaceId>,
    pub(crate) view: Retained<NewTabRowView>,
    title: Retained<NSTextField>,
}

impl NewTabRow {
    pub(crate) fn refresh_hover(&self) {
        self.view
            .setFillColor(&row_fill(None, pointer_over(&self.view)));
    }

    /// Fades the title out in the narrow sidebar.
    pub(crate) fn set_text_alpha(&self, alpha: f64) {
        self.title.setAlphaValue(alpha);
    }

    /// Names the row after its space for VoiceOver and the tooltip.
    pub(crate) fn set_space_name(&self, name: &str) {
        let label = NSString::from_str(&tr!("spaces-new-tab-in-named-space", name = name));
        self.view.setToolTip(Some(&label));
        self.view.setAccessibilityLabel(Some(&label));
    }
}

impl WindowController {
    /// A New Tab row for `space`, or the private window's (sized like a tab row) for `None`.
    pub(crate) fn make_new_tab_row(&self, space: Option<&SpaceId>) -> NewTabRow {
        let mtm = self.mtm();
        let view: Retained<NewTabRowView> = {
            let this = NewTabRowView::alloc(mtm).set_ivars(RefCell::new(space.cloned()));
            // SAFETY: Calls NSBox's designated initializer inherited from NSView.
            unsafe { msg_send![super(this), initWithFrame: objc2_foundation::NSRect::ZERO] }
        };
        view.setBoxType(NSBoxType::Custom);
        view.setTitlePosition(NSTitlePosition::NoTitle);
        view.setBorderWidth(0.0);
        view.setCornerRadius(TAB_ROW_CORNER_RADIUS);
        view.setFillColor(&NSColor::clearColor());
        view.setContentViewMargins(NSSize::new(0.0, 0.0));
        view.setTranslatesAutoresizingMaskIntoConstraints(false);

        let text = if space.is_some() {
            tr!("spaces-new-tab-row")
        } else {
            tr!("menu-new-tab")
        };
        let icon = NSImageView::new(mtm);
        icon.setImage(symbol_image("plus", &text).as_deref());
        icon.setImageScaling(NSImageScaling::ScaleNone);
        icon.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
        icon.setTranslatesAutoresizingMaskIntoConstraints(false);
        let title = NSTextField::labelWithString(&NSString::from_str(&text), mtm);
        let (font, height) = if space.is_some() {
            (
                NSFont::systemFontOfSize(NSFont::smallSystemFontSize()),
                SPACE_ROW_HEIGHT,
            )
        } else {
            (row_title_font(), TAB_ROW_HEIGHT)
        };
        title.setFont(Some(&font));
        title.setTextColor(Some(&NSColor::secondaryLabelColor()));
        title.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        title.setContentCompressionResistancePriority_forOrientation(
            1.0,
            NSLayoutConstraintOrientation::Horizontal,
        );
        title.setTranslatesAutoresizingMaskIntoConstraints(false);

        view.setAccessibilityElement(true);
        // SAFETY: Reads a constant defined by AppKit.
        view.setAccessibilityRole(Some(unsafe { NSAccessibilityButtonRole }));
        view.setToolTip(Some(&NSString::from_str(&text)));
        view.setAccessibilityLabel(Some(&NSString::from_str(&text)));
        icon.setAccessibilityElement(false);
        title.setAccessibilityElement(false);

        let content = view.contentView().expect("NSBox has a content view");
        content.addSubview(&icon);
        content.addSubview(&title);
        for constraint in [
            view.heightAnchor().constraintEqualToConstant(height),
            icon.centerYAnchor()
                .constraintEqualToAnchor(&content.centerYAnchor()),
            title
                .trailingAnchor()
                .constraintLessThanOrEqualToAnchor_constant(
                    &content.trailingAnchor(),
                    -ROW_TEXT_INSET,
                ),
            title
                .centerYAnchor()
                .constraintEqualToAnchor(&content.centerYAnchor()),
        ] {
            constraint.setActive(true);
        }
        place_icon_and_title(&content, &icon, &title, space.is_some());
        track_hover(&view);
        NewTabRow {
            space: space.cloned(),
            view,
            title,
        }
    }

    /// The row of `space`, made and added to `tab_list` the first time.
    pub(crate) fn space_new_tab_row(
        &self,
        tab_list: &objc2_app_kit::NSStackView,
        space: &SpaceId,
    ) -> Retained<NewTabRowView> {
        let existing = self
            .ivars()
            .new_tab_rows
            .borrow()
            .iter()
            .find(|row| row.space.as_ref() == Some(space))
            .map(|row| row.view.clone());
        if let Some(view) = existing {
            return view;
        }
        let row = self.make_new_tab_row(Some(space));
        tab_list.addArrangedSubview(&row.view);
        row.view
            .widthAnchor()
            .constraintEqualToAnchor(&tab_list.widthAnchor())
            .setActive(true);
        let view = row.view.clone();
        self.ivars().new_tab_rows.borrow_mut().push(row);
        view
    }

    /// Updates the rows of the spaces in `keep` and removes the others.
    pub(crate) fn refresh_new_tab_rows(&self, keep: &[SpaceId], text_alpha: f64) {
        self.ivars().new_tab_rows.borrow_mut().retain(|row| {
            let space = row.space.as_ref().and_then(space::get);
            let alive = space.as_ref().is_some_and(|space| keep.contains(&space.id));
            match space.filter(|_| alive) {
                Some(space) => {
                    row.set_space_name(&space.name);
                    row.set_text_alpha(text_alpha);
                }
                None => row.view.removeFromSuperview(),
            }
            alive
        });
    }

    pub(crate) fn new_tab_row_pressed(&self, view: &NewTabRowView) {
        let space = view.ivars().borrow().clone();
        match space.as_ref().and_then(space::get) {
            Some(space) => self.new_tab_in_space(&space),
            None => self.open_blank_tab(),
        }
        self.refresh_sidebar_hover();
    }

    /// The center of `space`'s New Tab row in `view`'s coordinates, while it is shown.
    pub(crate) fn new_tab_row_center(&self, space: &SpaceId, view: &NSView) -> Option<f64> {
        let rows = self.ivars().new_tab_rows.borrow();
        let row = rows
            .iter()
            .find(|row| row.space.as_ref() == Some(space) && !row.view.isHidden())?;
        let frame = row.view.convertRect_toView(row.view.bounds(), Some(view));
        Some(frame.origin.y + frame.size.height / 2.0)
    }
}

/// The private window's row lines "+" up with the favicons and the text with tab titles; a
/// space's row puts them together in the middle, the text truncated when the row is narrow.
fn place_icon_and_title(content: &NSView, icon: &NSImageView, title: &NSTextField, centered: bool) {
    if centered {
        // "+" and the text together in the middle, the text truncated when the row is narrow.
        let pair = NSLayoutGuide::new();
        content.addLayoutGuide(&pair);
        title.setContentHuggingPriority_forOrientation(
            500.0,
            NSLayoutConstraintOrientation::Horizontal,
        );
        let middle = pair
            .centerXAnchor()
            .constraintEqualToAnchor(&content.centerXAnchor());
        middle.setPriority(750.0);
        for constraint in [
            middle,
            pair.leadingAnchor()
                .constraintEqualToAnchor(&icon.leadingAnchor()),
            pair.trailingAnchor()
                .constraintEqualToAnchor(&title.trailingAnchor()),
            icon.leadingAnchor()
                .constraintGreaterThanOrEqualToAnchor_constant(
                    &content.leadingAnchor(),
                    ROW_TEXT_INSET,
                ),
            title
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&icon.trailingAnchor(), CENTERED_GAP),
        ] {
            constraint.setActive(true);
        }
    } else {
        for constraint in [
            icon.leadingAnchor()
                .constraintEqualToAnchor_constant(&content.leadingAnchor(), TAB_ICON_LEADING),
            icon.widthAnchor().constraintEqualToConstant(FAVICON_SIZE),
            title
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&icon.trailingAnchor(), ROW_TITLE_GAP),
        ] {
            constraint.setActive(true);
        }
    }
}
