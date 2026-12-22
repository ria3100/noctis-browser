// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The line between two spaces in the all-spaces view. It is only drawn: clicks and the context
//! menu go to the list behind it, and VoiceOver skips it.

use std::cell::OnceCell;

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSBox, NSBoxType, NSLayoutConstraint, NSStackView, NSTitlePosition, NSView};
use objc2_foundation::{NSPoint, NSRect, NSSize};

use noctis_core::spaces::SpaceId;

use super::WindowController;
use super::sidebar::TAB_ICON_LEADING;

/// Room above and below the line.
const DIVIDER_MARGIN: f64 = 6.0;
/// The line's label color alpha in the light and dark themes.
const LINE_ALPHA: (f64, f64) = (0.12, 0.15);

pub(crate) struct Ivars {
    pub(crate) space: SpaceId,
    line_height: OnceCell<Retained<NSLayoutConstraint>>,
}

define_class!(
    #[unsafe(super(NSView, objc2_app_kit::NSResponder, objc2::runtime::NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisSpaceDividerView"]
    #[ivars = Ivars]
    pub(crate) struct SpaceDividerView;

    impl SpaceDividerView {
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, _point: NSPoint) -> Option<Retained<NSView>> {
            None
        }

        #[unsafe(method(viewDidChangeBackingProperties))]
        fn view_did_change_backing_properties(&self) {
            self.fit_line_to_pixel();
        }
    }
);

impl SpaceDividerView {
    fn new(mtm: MainThreadMarker, space: &SpaceId) -> Retained<Self> {
        let view = Self::alloc(mtm).set_ivars(Ivars {
            space: space.clone(),
            line_height: OnceCell::new(),
        });
        // SAFETY: Calls NSView's designated initializer once on a freshly allocated instance.
        let view: Retained<Self> = unsafe { msg_send![super(view), initWithFrame: NSRect::ZERO] };
        view.setTranslatesAutoresizingMaskIntoConstraints(false);
        let line = NSBox::new(mtm);
        line.setBoxType(NSBoxType::Custom);
        line.setTitlePosition(NSTitlePosition::NoTitle);
        line.setBorderWidth(0.0);
        // The sidebar's backdrop blends `separatorColor` into a lighter line than the background in
        // the light theme, so the line uses the same kind of color as the row fills.
        line.setFillColor(&crate::ui::label_fill_color(LINE_ALPHA.0, LINE_ALPHA.1));
        line.setTranslatesAutoresizingMaskIntoConstraints(false);
        view.addSubview(&line);
        let height = line.heightAnchor().constraintEqualToConstant(1.0);
        for constraint in [
            &*height,
            // Inset like the tabs' favicons and the headers' names, by the same on both sides.
            &line
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&view.leadingAnchor(), TAB_ICON_LEADING),
            &line
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&view.trailingAnchor(), -TAB_ICON_LEADING),
            &line
                .centerYAnchor()
                .constraintEqualToAnchor(&view.centerYAnchor()),
            &view
                .heightAnchor()
                .constraintEqualToConstant(DIVIDER_MARGIN * 2.0 + 1.0),
        ] {
            constraint.setActive(true);
        }
        let _ = view.ivars().line_height.set(height);
        view
    }

    /// Makes the line one device pixel thick.
    fn fit_line_to_pixel(&self) {
        if let Some(height) = self.ivars().line_height.get() {
            height.setConstant(self.convertSizeFromBacking(NSSize::new(0.0, 1.0)).height);
        }
    }
}

impl WindowController {
    /// `space`'s divider in `tab_list`, made the first time it is needed.
    pub(crate) fn space_divider(
        &self,
        tab_list: &NSStackView,
        space: &SpaceId,
        hidden: bool,
    ) -> Retained<NSView> {
        let view = self.make_space_divider(tab_list, space);
        view.setHidden(hidden);
        Retained::into_super(view)
    }

    fn make_space_divider(
        &self,
        tab_list: &NSStackView,
        space: &SpaceId,
    ) -> Retained<SpaceDividerView> {
        let existing = self
            .ivars()
            .space_dividers
            .borrow()
            .iter()
            .find(|view| view.ivars().space == *space)
            .cloned();
        if let Some(view) = existing {
            return view;
        }
        let view = SpaceDividerView::new(self.mtm(), space);
        tab_list.addArrangedSubview(&view);
        view.widthAnchor()
            .constraintEqualToAnchor(&tab_list.widthAnchor())
            .setActive(true);
        self.ivars().space_dividers.borrow_mut().push(view.clone());
        view
    }

    /// Removes the dividers of spaces not in `keep`.
    pub(crate) fn prune_space_dividers(&self, keep: &[SpaceId]) {
        self.ivars().space_dividers.borrow_mut().retain(|view| {
            let alive = keep.contains(&view.ivars().space);
            if !alive {
                view.removeFromSuperview();
            }
            alive
        });
    }
}
