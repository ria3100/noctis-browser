// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Address bar: input, suggestions and the security indicator.

use crate::cocoa::select_all_text;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{
    ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel,
};
use objc2_app_kit::{
    NSApplication, NSBox, NSBoxType, NSButton, NSColor, NSControl, NSEvent, NSEventType,
    NSFocusRingType, NSFont, NSLineBreakMode, NSResponder, NSStackView, NSTextField,
    NSTitlePosition, NSView,
};
use objc2_foundation::{NSArray, NSObject, NSObjectProtocol, NSPoint, NSString};

use crate::security;
use crate::ui::tokens::{color, fill, radius, spacing, text};
use crate::ui::{is_same_object, secondary_symbol_button, symbol_image};
use crate::window::WindowController;

define_class!(
    /// Container of the address bar contents. Clicks in the empty space above or below the text
    /// field go to the field, so the whole capsule is clickable.
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisAddressBarContent"]
    struct AddressBarContent;

    impl AddressBarContent {
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> Option<Retained<NSView>> {
            // SAFETY: Calls the superclass NSView implementation.
            let hit: Option<Retained<NSView>> = unsafe { msg_send![super(self), hitTest: point] };
            match hit {
                Some(view) if is_same_object(&*view, self) => self
                    .subviews()
                    .to_vec()
                    .into_iter()
                    .find(|subview| subview.isKindOfClass(NSTextField::class())),
                other => other,
            }
        }
    }
);

define_class!(
    /// Address text field. A click that starts editing selects all text so it can be retyped;
    /// a drag selection is kept as is.
    #[unsafe(super(NSTextField, NSControl, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisAddressField"]
    struct AddressField;

    impl AddressField {
        #[unsafe(method(becomeFirstResponder))]
        fn become_first_responder(&self) -> bool {
            // Edit the whole URL when the field shows it cut short.
            if let Some(full) = super::controller_for_view(self)
                .and_then(|controller| controller.active_web_view())
                .and_then(|web_view| crate::page_url::shown(&web_view))
                && self.stringValue().to_string() == crate::ui::display_text(&full)
            {
                self.setStringValue(&NSString::from_str(&full));
            }
            // SAFETY: Calls the superclass NSTextField implementation.
            let became: bool = unsafe { msg_send![super(self), becomeFirstResponder] };
            let by_click = NSApplication::sharedApplication(self.mtm())
                .currentEvent()
                .is_some_and(|e| e.r#type() == NSEventType::LeftMouseDown);
            SELECT_ALL_ON_CLICK.set(became && by_click);
            became
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            // SAFETY: Calls NSTextField's mouseDown:, which edits and tracks until mouse up.
            let _: () = unsafe { msg_send![super(self), mouseDown: event] };
            let caret_only = self
                .currentEditor()
                .is_some_and(|e| e.selectedRange().length == 0);
            if SELECT_ALL_ON_CLICK.replace(false)
                && caret_only
                && let Some(editor) = self.currentEditor()
            {
                // Select within the editor: selectText restarts editing, which sends the action
                // and reloads the page.
                // SAFETY: The sender is unused and may be nil.
                unsafe { editor.selectAll(None) };
            }
        }
    }
);

thread_local! {
    /// Set when a click focused the address bar; the text is selected when that click ends.
    static SELECT_ALL_ON_CLICK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

impl AddressBarContent {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        // SAFETY: Calls NSView's init.
        unsafe { msg_send![Self::alloc(mtm), init] }
    }
}

pub(crate) const ADDRESS_BAR_MIN_WIDTH: f64 = 240.0;

pub(crate) const ADDRESS_BAR_MAX_WIDTH: f64 = 640.0;

/// Leaves 8pt above and below in the 40pt toolbar. Taller than the ~23pt the toolbar allows
/// items, so toolbar.rs puts it in a container it can overflow.
pub(crate) const ADDRESS_BAR_HEIGHT: f64 = 24.0;

pub(crate) const ADDRESS_BAR_PADDING: f64 = spacing::STANDARD;

pub(crate) const PRIVATE_ADDRESS_BAR_ALPHA: f64 = 0.35;

/// Gap between the right edge and the bookmark star.
pub(crate) const BOOKMARK_BUTTON_INSET: f64 = spacing::SMALL;

const TRAILING_BUTTON_SPACING: f64 = spacing::SMALL;

/// Shown only on pages with a password field.
const PASSWORD_SYMBOL: &str = "key";

/// Tinted with the accent color while translated.
const TRANSLATE_SYMBOL: &str = "translate";

/// Ad blocking active / disabled for this site.
const BLOCKER_ON_SYMBOL: &str = "shield.lefthalf.filled";
const BLOCKER_OFF_SYMBOL: &str = "shield.slash";

impl WindowController {
    fn make_address_field(&self) -> Retained<NSTextField> {
        // SAFETY: An NSTextField class method called on the subclass returns a subclass instance.
        let address_bar: Retained<AddressField> = unsafe {
            msg_send![AddressField::class(), textFieldWithString: &*NSString::from_str("")]
        };
        let address_bar = Retained::into_super(address_bar);
        address_bar.setBezeled(false);
        address_bar.setDrawsBackground(false);
        address_bar.setFocusRingType(NSFocusRingType::None);
        address_bar.setUsesSingleLineMode(true);
        address_bar.setFont(Some(&NSFont::systemFontOfSize(text::body())));
        // White in dark appearance; the standard label color looks grayish.
        address_bar.setTextColor(Some(&crate::ui::appearance_color(
            color::text(),
            NSColor::whiteColor(),
        )));
        address_bar.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        address_bar.setPlaceholderString(Some(&NSString::from_str(&tr!(
            "window-address-placeholder"
        ))));
        address_bar.setTranslatesAutoresizingMaskIntoConstraints(false);
        // Only Return opens the input: losing focus (e.g. to settings) must not close settings or navigate.
        if let Some(cell) = address_bar.cell() {
            cell.setSendsActionOnEndEditing(false);
        }
        // SAFETY: `self` lives until the window closes; target and delegate are weak.
        unsafe {
            address_bar.setTarget(Some(self));
            address_bar.setAction(Some(sel!(addressEntered:)));
            // Receives controlTextDidChange: for suggestions.
            address_bar.setDelegate(Some(ProtocolObject::from_ref(self)));
        }
        address_bar
    }

    fn make_trailing_buttons(&self) -> (Retained<NSStackView>, [Retained<NSButton>; 6]) {
        let mtm = self.mtm();
        let popup_button = secondary_symbol_button(
            mtm,
            super::popups::POPUP_BLOCKED_SYMBOL,
            &tr!("window-popups-blocked"),
            self,
            sel!(showBlockedPopups:),
        );
        popup_button.setToolTip(Some(&NSString::from_str(&tr!("window-popups-blocked"))));
        let store_button = secondary_symbol_button(
            mtm,
            super::extension_store::STORE_SYMBOL,
            &tr!("extensions-add-to-noctis"),
            self,
            sel!(addExtensionFromPage:),
        );
        store_button.setToolTip(Some(&NSString::from_str(&tr!("extensions-add-to-noctis"))));
        store_button.setContentTintColor(Some(&color::text()));
        let password_button = secondary_symbol_button(
            mtm,
            PASSWORD_SYMBOL,
            &tr!("window-open-passwords"),
            self,
            sel!(openPasswordsApp:),
        );
        password_button.setToolTip(Some(&NSString::from_str(&tr!("window-open-passwords"))));
        let translate_button = secondary_symbol_button(
            mtm,
            TRANSLATE_SYMBOL,
            &tr!("window-translate"),
            self,
            sel!(translatePage:),
        );
        let blocker_button = secondary_symbol_button(
            mtm,
            BLOCKER_ON_SYMBOL,
            &tr!("window-ad-blocking"),
            self,
            sel!(toggleSiteContentBlocking:),
        );
        let bookmark_button = secondary_symbol_button(
            mtm,
            "star",
            &tr!("window-add-bookmark"),
            self,
            sel!(toggleBookmark:),
        );
        let trailing = NSStackView::stackViewWithViews(
            &NSArray::from_slice(&[
                store_button.as_super().as_super(),
                popup_button.as_super().as_super(),
                password_button.as_super().as_super(),
                translate_button.as_super().as_super(),
                blocker_button.as_super().as_super(),
                bookmark_button.as_super().as_super(),
            ]),
            mtm,
        );
        trailing.setSpacing(TRAILING_BUTTON_SPACING);
        trailing.setTranslatesAutoresizingMaskIntoConstraints(false);
        for button in [
            &store_button,
            &popup_button,
            &password_button,
            &translate_button,
            &blocker_button,
            &bookmark_button,
        ] {
            button.setHidden(true);
        }
        (
            trailing,
            [
                store_button,
                popup_button,
                password_button,
                translate_button,
                blocker_button,
                bookmark_button,
            ],
        )
    }

    /// Styles an address bar plate (also the second Split View capsule): rounded and filled for the
    /// current appearance, purple in private windows.
    pub(super) fn style_address_plate(&self, plate: &NSBox) {
        plate.setBoxType(NSBoxType::Custom);
        plate.setTitlePosition(NSTitlePosition::NoTitle);
        plate.setBorderWidth(0.0);
        plate.setCornerRadius(radius::ROW);
        plate.setContentViewMargins(objc2_foundation::NSSize::new(0.0, 0.0));
        let fill = if self.is_private() {
            crate::ui::with_alpha(&NSColor::systemPurpleColor(), PRIVATE_ADDRESS_BAR_ALPHA)
        } else {
            fill::color(fill::SELECTED)
        };
        plate.setFillColor(&fill);
        plate.setTranslatesAutoresizingMaskIntoConstraints(false);
    }

    fn make_address_plate(&self) -> Retained<NSBox> {
        let plate = NSBox::new(self.mtm());
        self.style_address_plate(&plate);
        plate
    }

    pub(super) fn make_address_bar(&self) {
        let mtm = self.mtm();
        let ivars = self.ivars();
        let address_bar = self.make_address_field();

        // A filled rounded plate, matching the sidebar tab rows (no Liquid Glass).
        let address_box = self.make_address_plate();
        if self.is_private() {
            address_bar.setPlaceholderString(Some(&NSString::from_str(&tr!(
                "window-address-placeholder-private"
            ))));
        }
        let content = AddressBarContent::new(mtm);
        address_box.setContentView(Some(&content));
        content.addSubview(&address_bar);
        // Leading lock: clicking shows connection details and the certificate.
        let security_button = secondary_symbol_button(
            mtm,
            "lock.fill",
            &tr!("window-secure-connection"),
            self,
            sel!(showSecurityInfo:),
        );
        security_button.setHidden(true);
        content.addSubview(&security_button);
        security_button
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&content.leadingAnchor(), BOOKMARK_BUTTON_INSET)
            .setActive(true);
        security_button
            .centerYAnchor()
            .constraintEqualToAnchor(&content.centerYAnchor())
            .setActive(true);
        let (
            trailing,
            [
                store_button,
                popup_button,
                password_button,
                translate_button,
                blocker_button,
                bookmark_button,
            ],
        ) = self.make_trailing_buttons();
        content.addSubview(&trailing);
        trailing
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&content.trailingAnchor(), -BOOKMARK_BUTTON_INSET)
            .setActive(true);
        trailing
            .centerYAnchor()
            .constraintEqualToAnchor(&content.centerYAnchor())
            .setActive(true);
        // The field's leading edge depends on whether the lock is shown (refresh_security_button).
        let leading_plain = address_bar
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&content.leadingAnchor(), ADDRESS_BAR_PADDING);
        leading_plain.setActive(true);
        let leading_with_icon = address_bar
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&security_button.trailingAnchor(), spacing::SMALL);
        address_bar
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&trailing.leadingAnchor(), -spacing::SMALL)
            .setActive(true);
        address_bar
            .centerYAnchor()
            .constraintEqualToAnchor(&content.centerYAnchor())
            .setActive(true);
        address_box
            .heightAnchor()
            .constraintEqualToConstant(ADDRESS_BAR_HEIGHT)
            .setActive(true);
        // Width constraints go on the holder, which splits in two in Split View.
        let holder = self.make_address_holder(&address_box);
        let _ = ivars.address_holder.set(holder);
        let _ = ivars.address_box.set(address_box);
        let _ = ivars.bookmark_button.set(bookmark_button);
        let _ = ivars.translate_button.set(translate_button);
        let _ = ivars.password_button.set(password_button);
        let _ = ivars.popup_button.set(popup_button);
        let _ = ivars.store_button.set(store_button);
        let _ = ivars.blocker_button.set(blocker_button);
        let _ = ivars
            .security_button
            .set((security_button, leading_plain, leading_with_icon));
        let _ = ivars.address_bar.set(address_bar);
    }

    pub(crate) fn select_address_bar(&self) {
        if let Some(field) = self.ivars().address_bar.get() {
            select_all_text(field);
        }
    }

    pub(crate) fn is_address_bar(&self, control: &NSControl) -> bool {
        self.ivars()
            .address_bar
            .get()
            .is_some_and(|a| is_same_object(&**a, control))
    }

    pub(crate) fn is_find_field(&self, control: &NSControl) -> bool {
        self.ivars()
            .find_bar
            .get()
            .is_some_and(|f| is_same_object(&*f.field, control))
    }

    pub(crate) fn refresh_security_button(&self) {
        let Some((button, leading_plain, leading_with_icon)) = self.ivars().security_button.get()
        else {
            return;
        };
        // No page lock while settings are shown.
        let symbol = self
            .active_web_view()
            .filter(|_| !self.settings_visible())
            .and_then(|web_view| security::symbol(security::state(&web_view)));
        if let Some((name, label)) = symbol {
            button.setImage(symbol_image(name, &label).as_deref());
            button.setToolTip(Some(&NSString::from_str(&label)));
            button.setHidden(false);
            leading_plain.setActive(false);
            leading_with_icon.setActive(true);
        } else {
            button.setHidden(true);
            leading_with_icon.setActive(false);
            leading_plain.setActive(true);
        }
    }
}

impl WindowController {
    /// Shown on web pages in another language than the user's, and while translating or
    /// translated (`page_language`).
    pub(crate) fn refresh_translate_button(&self) {
        let Some(button) = self.ivars().translate_button.get() else {
            return;
        };
        if let Some(tab) = self.active_tab() {
            self.check_page_language(tab);
        }
        let translation = self.active_translation();
        let shown = self.active_host().is_some()
            && !self.settings_visible()
            && super::page_language::shows_button(translation, self.active_page_language());
        if button.isHidden() == shown {
            button.setHidden(!shown);
        }
        let (tint, tip) = match translation {
            super::translation::Translation::Original => {
                (color::secondary_text(), tr!("window-translate-page"))
            }
            super::translation::Translation::Translating(_) => {
                (color::text(), tr!("window-translating"))
            }
            super::translation::Translation::Translated => {
                (color::text(), tr!("window-show-original"))
            }
        };
        button.setContentTintColor(Some(&tint));
        button.setToolTip(Some(&NSString::from_str(&tip)));
    }

    /// Shown on web pages where an ad was blocked (`ad_blocks`), and on sites where blocking is
    /// off so it can be turned back on; hidden when ad blocking can't apply.
    pub(crate) fn refresh_blocker_button(&self) {
        let Some(button) = self.ivars().blocker_button.get() else {
            return;
        };
        let host = self.active_host();
        let usable =
            crate::content_blocker::enabled() && host.is_some() && !self.settings_visible();
        let excepted = host.as_ref().is_some_and(|host| {
            crate::space::data_scope(&self.current_scope())
                .is_some_and(|scope| crate::content_blocker::is_exception(&scope, host))
        });
        let shown = usable && (excepted || self.active_page_blocked_ads());
        if button.isHidden() == shown {
            button.setHidden(!shown);
        }
        let Some(host) = host.filter(|_| shown) else {
            return;
        };
        let domain = crate::content_blocker::site_domain(&host);
        let (symbol, tip) = if excepted {
            (
                BLOCKER_OFF_SYMBOL,
                tr!("window-blocker-off", domain = domain),
            )
        } else {
            (BLOCKER_ON_SYMBOL, tr!("window-blocker-on", domain = domain))
        };
        button.setImage(symbol_image(symbol, &tr!("window-ad-blocking")).as_deref());
        button.setToolTip(Some(&NSString::from_str(&tip)));
    }
}
