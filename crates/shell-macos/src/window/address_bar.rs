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
use objc2_foundation::{NSArray, NSCopying, NSObject, NSObjectProtocol, NSPoint, NSRect, NSString};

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
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, dirty: NSRect) {
            if !draw_eliding_host(self) {
                // SAFETY: Calls the superclass NSTextField implementation.
                let _: () = unsafe { msg_send![super(self), drawRect: dirty] };
            }
        }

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

define_class!(
    /// A label showing a URL that keeps the end of the host visible (`draw_eliding_host`).
    #[unsafe(super(NSTextField, NSControl, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisHostElidingLabel"]
    pub(crate) struct HostElidingLabel;

    impl HostElidingLabel {
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, dirty: NSRect) {
            if !draw_eliding_host(self) {
                // SAFETY: Calls the superclass NSTextField implementation.
                let _: () = unsafe { msg_send![super(self), drawRect: dirty] };
            }
        }
    }
);

impl HostElidingLabel {
    pub(crate) fn label(mtm: MainThreadMarker) -> Retained<NSTextField> {
        // SAFETY: An NSTextField class method called on the subclass returns a subclass instance.
        let label: Retained<Self> =
            unsafe { msg_send![Self::class(), labelWithString: &*NSString::from_str("")] };
        let _ = mtm;
        Retained::into_super(label)
    }
}

/// Byte index in `host` (which may end with a port) where its registrable domain starts, roughly:
/// the last two labels, or three for a short second-level label under a country code (`co.uk`).
pub(super) fn registrable_start(host: &str) -> usize {
    let name = &host[..host.rfind(':').unwrap_or(host.len())];
    let dots: Vec<usize> = name.match_indices('.').map(|(i, _)| i).collect();
    let labels: Vec<&str> = name.split('.').collect();
    let country_second_level = labels.len() >= 3
        && labels[labels.len() - 1].len() == 2
        && labels[labels.len() - 2].len() <= 3;
    let keep = if country_second_level { 3 } else { 2 };
    match dots.len().checked_sub(keep) {
        Some(index) => dots[index] + 1,
        None => 0,
    }
}

/// A URL with the start of its host replaced by "…" when the URL does not fit (`fits`) and its
/// host would be cut, so that the end of the host, with the registrable domain, stays in view.
/// `None` when nothing needs to change.
pub(crate) fn elide_host(text: &str, fits: impl Fn(&str) -> bool) -> Option<String> {
    let start = text.find("://")? + 3;
    if fits(text) {
        return None;
    }
    let rest = &text[start..];
    let authority = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    let host_start = start + authority.rfind('@').map_or(0, |i| i + 1);
    let host_end = start + authority.len();
    let (head, host, tail) = (
        &text[..host_start],
        &text[host_start..host_end],
        &text[host_end..],
    );
    // With more after the host, the field ends what it shows with "…", which needs room too.
    let ends_cut = if tail.is_empty() { "" } else { "…" };
    let fits_up_to_host = |shown: &str| fits(&format!("{shown}{ends_cut}"));
    if host.is_empty() || host.starts_with('[') || fits_up_to_host(&text[..host_end]) {
        return None;
    }
    // The fewest characters cut from the start of the host that let it fit, never cutting into
    // the registrable domain; without the scheme when that does not fit.
    let domain = registrable_start(host);
    let cuts: Vec<usize> = host
        .char_indices()
        .map(|(i, _)| i)
        .skip(1)
        .take_while(|&i| i <= domain)
        .collect();
    let shortest = |head: &str| {
        let shown = |cut: usize| format!("{head}…{}", &host[cut..]);
        let first = cuts.partition_point(|&cut| !fits_up_to_host(&shown(cut)));
        cuts.get(first).map(|&cut| shown(cut))
    };
    let mut shown = shortest(head)
        .or_else(|| shortest(""))
        .unwrap_or_else(|| format!("…{}", &host[domain..]));
    shown.push_str(tail);
    Some(shown)
}

/// Draws `field`'s text with `elide_host` applied while it is not being edited; false when the
/// field draws itself (editing, or nothing to elide). The text itself (what VoiceOver reads and
/// what editing starts from) is not changed.
fn draw_eliding_host(field: &NSTextField) -> bool {
    if field.currentEditor().is_some() {
        return false;
    }
    let Some(cell) = field.cell() else {
        return false;
    };
    let bounds = field.bounds();
    let copy = cell.copy();
    let fits = |text: &str| {
        copy.setStringValue(&NSString::from_str(text));
        copy.cellSize().width <= bounds.size.width
    };
    let Some(shown) = elide_host(&field.stringValue().to_string(), fits) else {
        return false;
    };
    copy.setStringValue(&NSString::from_str(&shown));
    copy.drawWithFrame_inView(bounds, field);
    true
}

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
pub(super) const PASSWORD_SYMBOL: &str = "key";

/// Tinted with the accent color while translated.
pub(super) const TRANSLATE_SYMBOL: &str = "translate";

/// Ad blocking active / disabled for this site.
pub(super) const BLOCKER_ON_SYMBOL: &str = "shield.lefthalf.filled";
pub(super) const BLOCKER_OFF_SYMBOL: &str = "shield.slash";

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
        if self.add_swift_address_content(&address_box, &address_bar) {
            address_box
                .heightAnchor()
                .constraintEqualToConstant(ADDRESS_BAR_HEIGHT)
                .setActive(true);
            let holder = self.make_address_holder(&address_box);
            let _ = ivars.address_holder.set(holder);
            let _ = ivars.address_box.set(address_box);
            let _ = ivars.address_bar.set(address_bar);
            return;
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
        // The field's leading edge depends on whether the lock is shown (draw_security_button).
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

    /// The lock's symbol and label, if shown (not while settings are shown).
    pub(super) fn security_button_state(&self) -> Option<(&'static str, String)> {
        self.active_web_view()
            .filter(|_| !self.settings_visible())
            .and_then(|web_view| security::symbol(security::state(&web_view)))
    }

    pub(super) fn draw_security_button(&self, symbol: Option<&(&'static str, String)>) {
        let Some((button, leading_plain, leading_with_icon)) = self.ivars().security_button.get()
        else {
            return;
        };
        if let Some((name, label)) = symbol {
            button.setImage(symbol_image(name, label).as_deref());
            button.setToolTip(Some(&NSString::from_str(label)));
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

/// The translate button: whether it is shown, and the page's translation.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct TranslateButton {
    pub(super) shown: bool,
    pub(super) translation: super::translation::Translation,
}

/// The shown ad blocking button: the site's domain and whether blocking is off there.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct BlockerButton {
    pub(super) domain: String,
    pub(super) excepted: bool,
}

impl WindowController {
    /// Shown on web pages in another language than the user's, and while translating or
    /// translated (`page_language`).
    pub(crate) fn refresh_translate_button(&self) {
        if let Some(tab) = self.active_tab() {
            self.check_page_language(tab);
        }
        let state = self.translate_button_state();
        self.draw_translate_button(state);
        self.note_toolbar_drawn(|shown| shown.translate = state);
    }

    pub(super) fn translate_button_state(&self) -> TranslateButton {
        let translation = self.active_translation();
        let shown = self.active_host().is_some()
            && !self.settings_visible()
            && super::page_language::shows_button(translation, self.active_page_language());
        TranslateButton { shown, translation }
    }

    pub(super) fn draw_translate_button(&self, state: TranslateButton) {
        let Some(button) = self.ivars().translate_button.get() else {
            return;
        };
        let TranslateButton { shown, translation } = state;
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
            // The one toggle shown in the accent: the page differs from what the site sent.
            super::translation::Translation::Translated => {
                (color::accent(), tr!("window-show-original"))
            }
        };
        button.setContentTintColor(Some(&tint));
        button.setToolTip(Some(&NSString::from_str(&tip)));
    }

    /// Shown on web pages where an ad was blocked (`ad_blocks`), and on sites where blocking is
    /// off so it can be turned back on; hidden when ad blocking can't apply.
    pub(crate) fn refresh_blocker_button(&self) {
        let state = self.blocker_button_state();
        self.draw_blocker_button(state.as_ref());
        self.note_toolbar_drawn(|shown| shown.blocker = state);
    }

    /// The site's domain and whether blocking is off there, if the button is shown.
    pub(super) fn blocker_button_state(&self) -> Option<BlockerButton> {
        let host = self.active_host();
        let usable =
            crate::content_blocker::enabled() && host.is_some() && !self.settings_visible();
        let excepted = host.as_ref().is_some_and(|host| {
            crate::space::data_scope(&self.current_scope())
                .is_some_and(|scope| crate::content_blocker::is_exception(&scope, host))
        });
        let shown = usable && (excepted || self.active_page_blocked_ads());
        host.filter(|_| shown).map(|host| BlockerButton {
            domain: crate::content_blocker::site_domain(&host),
            excepted,
        })
    }

    pub(super) fn draw_blocker_button(&self, state: Option<&BlockerButton>) {
        let Some(button) = self.ivars().blocker_button.get() else {
            return;
        };
        let shown = state.is_some();
        if button.isHidden() == shown {
            button.setHidden(!shown);
        }
        let Some(BlockerButton { domain, excepted }) = state else {
            return;
        };
        let domain = domain.clone();
        let (symbol, tip) = if *excepted {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn fits(width: usize) -> impl Fn(&str) -> bool {
        move |text: &str| text.chars().count() <= width
    }

    #[test]
    fn long_hosts_keep_their_end() {
        let url = "https://login.bank.example.com.account-verify.secure.evil.test/signin?x=1";
        let shown = elide_host(url, fits(40)).unwrap();
        assert!(shown.starts_with("https://…"), "{shown}");
        assert!(shown.contains("secure.evil.test/signin"), "{shown}");
        let host_part = shown.split('/').nth(2).unwrap();
        assert!(
            format!("https://{host_part}").chars().count() <= 40,
            "{shown}"
        );
    }

    #[test]
    fn urls_that_fit_or_whose_host_fits_are_unchanged() {
        assert_eq!(elide_host("https://example.com/a", fits(40)), None);
        let long_path = format!("https://example.com/{}", "a".repeat(100));
        assert_eq!(
            elide_host(&long_path, fits(40)),
            None,
            "the tail is cut as before"
        );
        assert_eq!(elide_host("about:blank", fits(5)), None, "no host");
        assert_eq!(
            elide_host("https://[::1]:8080/a/b/c", fits(5)),
            None,
            "IPv6"
        );
    }

    #[test]
    fn the_fields_own_ellipsis_after_the_host_is_counted() {
        let url = "https://aaaa.bbbb.cccc.evil.test/signin";
        let up_to_host = "https://aaaa.bbbb.cccc.evil.test".chars().count();
        // The host alone fits, but not with the "…" the field puts after it.
        let shown = elide_host(url, fits(up_to_host)).unwrap();
        let before_tail = shown.strip_suffix("/signin").unwrap();
        assert!(before_tail.starts_with("https://…"), "{shown}");
        assert!(before_tail.ends_with("evil.test"), "{shown}");
        assert!(before_tail.chars().count() < up_to_host, "{shown}");
        assert_eq!(
            elide_host(url, fits(up_to_host + 1)),
            None,
            "host and … fit"
        );
        let bare = "https://aaaa.bbbb.cccc.evil.test";
        assert_eq!(
            elide_host(bare, fits(up_to_host)),
            None,
            "nothing after the host"
        );
    }

    #[test]
    fn very_narrow_fields_drop_the_scheme() {
        let shown = elide_host("https://aaaaaaaaaaaaaaaa.evil.test/x", fits(12)).unwrap();
        assert!(shown.starts_with('…'), "{shown}");
        assert!(shown.contains("evil.test"), "{shown}");
        let shown = elide_host("https://aaaaaaaaaaaaaaaa.evil.co.uk/x", fits(9)).unwrap();
        assert!(shown.starts_with("…evil.co.uk"), "{shown}");
    }

    #[test]
    fn registrable_domains_are_found_roughly() {
        fn start(host: &str) -> &str {
            &host[registrable_start(host)..]
        }
        assert_eq!(start("a.b.example.com"), "example.com");
        assert_eq!(start("a.example.co.uk"), "example.co.uk");
        assert_eq!(start("example.com:8080"), "example.com:8080");
        assert_eq!(start("localhost"), "localhost");
    }

    #[test]
    fn user_info_and_ports_stay_around_the_host() {
        let shown = elide_host(
            "https://user@aaaaaaaaaaaaaaaaaaaa.evil.test:8443/x",
            fits(32),
        )
        .unwrap();
        assert!(shown.starts_with("https://user@…"), "{shown}");
        assert!(shown.ends_with("evil.test:8443/x"), "{shown}");
    }
}
