// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Address bar: input, suggestions and the security indicator.

use crate::cocoa::select_all_text;
use objc2::rc::Retained;
use objc2::runtime::{ProtocolObject, Sel};
use objc2::{
    ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel,
};
use objc2_app_kit::{
    NSApplication, NSBox, NSBoxType, NSButton, NSColor, NSControl, NSEvent, NSEventType,
    NSFocusRingType, NSFont, NSLineBreakMode, NSResponder, NSStackView, NSTextField, NSTextView,
    NSTitlePosition, NSView,
};
use objc2_foundation::{NSArray, NSObject, NSObjectProtocol, NSPoint, NSString};
use url::Url;

use crate::ui::{is_same_object, secondary_symbol_button, symbol_image};
use crate::webkit::load;
use crate::window::WindowController;
use crate::{library, security, suggestions};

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

/// Matches the sidebar tab rows.
pub(crate) const ADDRESS_BAR_CORNER_RADIUS: f64 = super::sidebar::TAB_ROW_CORNER_RADIUS;

pub(crate) const ADDRESS_BAR_FONT_SIZE: f64 = 13.0;

/// Background opacity, relative to the label color.
pub(crate) const ADDRESS_BAR_FILL_ALPHA: f64 = 0.1;

/// Dark appearance; matches the active tab row in the sidebar.
const ADDRESS_BAR_DARK_FILL_ALPHA: f64 = 0.18;

pub(crate) const ADDRESS_BAR_PADDING: f64 = 10.0;

pub(crate) const PRIVATE_ADDRESS_BAR_ALPHA: f64 = 0.35;

/// Gap between the right edge and the bookmark star.
pub(crate) const BOOKMARK_BUTTON_INSET: f64 = 6.0;

const TRAILING_BUTTON_SPACING: f64 = 6.0;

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
        address_bar.setFont(Some(&NSFont::systemFontOfSize(ADDRESS_BAR_FONT_SIZE)));
        // White in dark appearance; the standard label color looks grayish.
        address_bar.setTextColor(Some(&crate::ui::appearance_color(
            NSColor::labelColor(),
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

    fn make_trailing_buttons(&self) -> (Retained<NSStackView>, [Retained<NSButton>; 7]) {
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
        store_button.setContentTintColor(Some(&objc2_app_kit::NSColor::controlAccentColor()));
        let password_button = secondary_symbol_button(
            mtm,
            PASSWORD_SYMBOL,
            &tr!("window-open-passwords"),
            self,
            sel!(openPasswordsApp:),
        );
        password_button.setToolTip(Some(&NSString::from_str(&tr!("window-open-passwords"))));
        let reader_button = secondary_symbol_button(
            mtm,
            super::reader::READER_SYMBOL,
            &tr!("window-reader-mode"),
            self,
            sel!(toggleReader:),
        );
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
                reader_button.as_super().as_super(),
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
            &reader_button,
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
                reader_button,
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
        plate.setCornerRadius(ADDRESS_BAR_CORNER_RADIUS);
        plate.setContentViewMargins(objc2_foundation::NSSize::new(0.0, 0.0));
        let fill = if self.is_private() {
            NSColor::systemPurpleColor().colorWithAlphaComponent(PRIVATE_ADDRESS_BAR_ALPHA)
        } else {
            crate::ui::label_fill_color(ADDRESS_BAR_FILL_ALPHA, ADDRESS_BAR_DARK_FILL_ALPHA)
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
                reader_button,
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
            .constraintEqualToAnchor_constant(&security_button.trailingAnchor(), 4.0);
        address_bar
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&trailing.leadingAnchor(), -4.0)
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
        let _ = ivars.reader_button.set(reader_button);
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

    /// Handles ↑↓ to choose suggestions and esc to close them. Returns true if handled.
    pub(crate) fn address_bar_command(&self, text_view: &NSTextView, command: Sel) -> bool {
        let Some(popup) = self.ivars().suggestions.get().filter(|p| p.is_visible()) else {
            return false;
        };
        let delta = if command == sel!(moveDown:) {
            1
        } else if command == sel!(moveUp:) {
            -1
        } else if command == sel!(cancelOperation:) {
            text_view.setString(&NSString::from_str(&popup.typed()));
            self.hide_suggestions();
            return true;
        } else {
            return false;
        };
        if let Some(text) = popup.move_selection(delta) {
            text_view.setString(&NSString::from_str(&text));
        }
        true
    }

    pub(crate) fn update_suggestions(&self) {
        let (Some(window), Some(address_bar), Some(anchor)) = (
            self.ivars().window.get(),
            self.ivars().address_bar.get(),
            self.ivars().address_box.get(),
        ) else {
            return;
        };
        let typed = address_bar.currentEditor().map_or_else(
            || address_bar.stringValue().to_string(),
            |editor| editor.string().to_string(),
        );
        let items = if typed.trim().is_empty() {
            Vec::new()
        } else {
            library::with_storage(&self.library_space(), |s| {
                s.suggestions(&typed, suggestions::LIMIT)
            })
            .and_then(Result::ok)
            .unwrap_or_default()
        };
        let popup = self
            .ivars()
            .suggestions
            .get_or_init(|| suggestions::SuggestionsPopup::new(self.mtm()));
        popup.show(window, anchor, &typed, items);
    }

    pub(crate) fn hide_suggestions(&self) {
        if let Some(popup) = self.ivars().suggestions.get() {
            popup.hide();
        }
    }

    pub(crate) fn suggestion_clicked(&self, index: usize) {
        let url = self
            .ivars()
            .suggestions
            .get()
            .and_then(|p| p.url_at(index))
            .and_then(|u| Url::parse(&u).ok());
        self.hide_suggestions();
        let Some(url) = url else {
            return;
        };
        if self.active_web_view().is_none() {
            self.open_blank_tab();
        }
        if let Some(web_view) = self.active_web_view() {
            if let Some(address_bar) = self.ivars().address_bar.get() {
                address_bar.setStringValue(&NSString::from_str(url.as_str()));
            }
            load(&web_view, &url);
            if let Some(window) = self.ivars().window.get() {
                window.makeFirstResponder(Some(&web_view));
            }
        }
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
    /// Hidden on non-web pages.
    pub(crate) fn refresh_translate_button(&self) {
        let Some(button) = self.ivars().translate_button.get() else {
            return;
        };
        button.setHidden(self.active_host().is_none() || self.settings_visible());
        let (tint, tip) = match self.active_translation() {
            super::translation::Translation::Original => {
                (NSColor::secondaryLabelColor(), tr!("window-translate-page"))
            }
            super::translation::Translation::Translating(_) => {
                (NSColor::controlAccentColor(), tr!("window-translating"))
            }
            super::translation::Translation::Translated => {
                (NSColor::controlAccentColor(), tr!("window-show-original"))
            }
        };
        button.setContentTintColor(Some(&tint));
        button.setToolTip(Some(&NSString::from_str(&tip)));
        self.refresh_reader_button();
    }

    /// Hidden when ad blocking can't apply.
    pub(crate) fn refresh_blocker_button(&self) {
        let Some(button) = self.ivars().blocker_button.get() else {
            return;
        };
        let host = self.active_host();
        let usable =
            crate::content_blocker::enabled() && host.is_some() && !self.settings_visible();
        button.setHidden(!usable);
        let Some(host) = host.filter(|_| usable) else {
            return;
        };
        let domain = crate::content_blocker::site_domain(&host);
        let (symbol, tip) =
            if crate::content_blocker::is_exception(self.current_space().as_deref(), &host) {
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
