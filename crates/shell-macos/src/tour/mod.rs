// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Introductory tour: welcome, import, appearance, agents and terminal, done.
//!
//! On first launch it is shown instead of the browser window, which opens when the tour ends.
//! It can be shown again from Settings and the Help menu. Every control writes the real setting
//! immediately, so leaving early keeps what was changed. The window is always dark.

mod pages;
mod preview;
mod swift;

use std::cell::{Cell, OnceCell, RefCell};

use noctis_agent::adapter::AgentKind;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSAnimatablePropertyContainer, NSAnimationContext, NSAppearance,
    NSAppearanceCustomization, NSAppearanceNameDarkAqua, NSApplication, NSBox, NSButton, NSEvent,
    NSPopUpButton, NSProgressIndicator, NSResponder, NSSwitch, NSTextField, NSView, NSWindow,
    NSWindowButton, NSWindowDelegate, NSWindowStyleMask, NSWindowTitleVisibility,
};
use objc2_foundation::{
    NSNotification, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString,
};
use url::Url;

use crate::ui::animation_duration;
use crate::ui::button::{Kind as ButtonKind, button as ui_button};
use crate::ui::tokens::{color, motion, spacing};

/// Raise to show a revised tour once to everyone who saw an older one.
const TOUR_VERSION: isize = 1;

/// NSUserDefaults key: the last tour version seen.
const DEFAULTS_TOUR_VERSION: &str = "TourVersion";

/// Debug aid: shows the first-launch tour even with a temporary profile or after it was seen;
/// a number opens that step (0 is the welcome page).
const DEBUG_TOUR_ENV: &str = "NOCTIS_DEBUG_TOUR";

const WINDOW_WIDTH: f64 = 880.0;
const WINDOW_HEIGHT: f64 = 600.0;

/// Height of the area above the pages (title bar and step dots) and of the bottom bar.
const TOP_HEIGHT: f64 = 52.0;
const BOTTOM_HEIGHT: f64 = 64.0;

/// Step dots: diameter, spacing, and vertical center.
const DOT_SIZE: f64 = 7.0;
const DOT_SPACING: f64 = spacing::STANDARD;
const DOT_CENTER_Y: f64 = 30.0;
const DOT_INACTIVE_ALPHA: f64 = 0.25;

/// Bottom bar buttons: horizontal inset, spacing, and width.
const BAR_INSET: f64 = spacing::SECTION;
const BAR_BUTTON_SPACING: f64 = spacing::MEDIUM;
const BAR_BUTTON_WIDTH: f64 = 96.0;

/// Fade-in duration of a page when the step changes.
const STEP_FADE_DURATION: f64 = motion::STANDARD;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Step {
    Welcome,
    Import,
    Appearance,
    Agents,
    Done,
}

impl Step {
    const ALL: [Self; 5] = [
        Self::Welcome,
        Self::Import,
        Self::Appearance,
        Self::Agents,
        Self::Done,
    ];

    /// The bottom bar is for the steps between the welcome and done pages, which have their own button.
    fn has_bar(self) -> bool {
        !matches!(self, Self::Welcome | Self::Done)
    }
}

/// How the tour was opened.
pub(crate) enum Launch {
    /// Instead of the first browser window; `url` (from the command line) opens when it ends.
    First { url: Option<Url> },
    /// From Settings or the Help menu, with browser windows already open.
    Later,
}

/// Whether to show the tour instead of the first browser window. Users who already used Noctis
/// (it has saved tabs) are marked as having seen it.
pub(crate) fn should_show_at_launch() -> bool {
    if std::env::var_os(DEBUG_TOUR_ENV).is_some() {
        return true;
    }
    if crate::profile::is_temporary() || seen_version() >= TOUR_VERSION {
        return false;
    }
    if crate::session::exists() {
        mark_seen();
        return false;
    }
    true
}

fn seen_version() -> isize {
    crate::defaults::store().integerForKey(&NSString::from_str(DEFAULTS_TOUR_VERSION))
}

fn mark_seen() {
    crate::defaults::store()
        .setInteger_forKey(TOUR_VERSION, &NSString::from_str(DEFAULTS_TOUR_VERSION));
}

thread_local! {
    static TOUR: RefCell<Option<Retained<TourController>>> = const { RefCell::new(None) };
}

fn current() -> Option<Retained<TourController>> {
    TOUR.with(|t| t.borrow().clone())
}

/// Shows the tour, or brings it forward if it is already open.
pub(crate) fn show(mtm: MainThreadMarker, launch: Launch) {
    if bring_forward() {
        return;
    }
    let controller = TourController::new(mtm, launch);
    TOUR.with(|t| t.replace(Some(controller.clone())));
    controller.build();
}

/// Brings an open tour forward; false if none is open.
pub(crate) fn bring_forward() -> bool {
    let Some(controller) = current() else {
        return false;
    };
    if let Some(window) = controller.ivars().window.get() {
        window.makeKeyAndOrderFront(None);
    }
    true
}

/// While the first-launch tour is open there is no browser window, so actions that open windows
/// or tabs are disabled.
pub(crate) fn first_launch_active() -> bool {
    current().is_some_and(|c| c.ivars().first.get())
}

/// The import step's controls.
#[derive(Default)]
pub(crate) struct ImportUi {
    pub(crate) sources: Vec<noctis_storage::import::Source>,
    pub(crate) radios: Vec<Retained<NSButton>>,
    pub(crate) space: Option<Retained<NSPopUpButton>>,
    pub(crate) button: Option<Retained<NSButton>>,
    pub(crate) spinner: Option<Retained<NSProgressIndicator>>,
    pub(crate) status: Option<Retained<NSTextField>>,
    pub(crate) settings: Option<Retained<NSButton>>,
}

/// One external agent row on the agents step.
pub(crate) struct ClientRow {
    pub(crate) client: crate::agent::client_config::Client,
    pub(crate) description: Retained<NSTextField>,
    pub(crate) button: Retained<NSButton>,
}

#[derive(Default)]
pub(crate) struct Ivars {
    window: OnceCell<Retained<NSWindow>>,
    first: Cell<bool>,
    url: RefCell<Option<Url>>,
    step: Cell<usize>,
    pages: RefCell<Vec<Retained<NSView>>>,
    dots: RefCell<Vec<Retained<NSBox>>>,
    dots_view: OnceCell<Retained<NSView>>,
    bar: OnceCell<Retained<NSView>>,
    back: OnceCell<Retained<NSButton>>,
    pub(crate) import: RefCell<ImportUi>,
    pub(crate) preview: RefCell<Option<preview::Preview>>,
    /// Status labels of the chat agents, in `AgentKind::ALL` order.
    pub(crate) agent_status: RefCell<Vec<Retained<NSTextField>>>,
    pub(crate) clients: RefCell<Vec<ClientRow>>,
    /// Set once the window starts closing, so ending happens once.
    ended: Cell<bool>,
    /// With `NOCTIS_SWIFT_UI=1`, the Swift screen that shows the pages instead of the views
    /// above, and the state it is drawn from.
    swift: OnceCell<crate::swift_ui::SwiftView>,
    found: RefCell<Option<Vec<bool>>>,
    import_status: RefCell<Option<crate::swift_ui::contract::TourImportStatus>>,
}

define_class!(
    /// Content view: top-down layout, and Esc ends the tour from anywhere in the window.
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisTourView"]
    struct TourView;

    impl TourView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(cancelOperation:))]
        fn cancel_operation(&self, _sender: Option<&AnyObject>) {
            end_tour();
        }

        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, event: &NSEvent) -> bool {
            let escape = event
                .charactersIgnoringModifiers()
                .is_some_and(|c| c.to_string() == "\u{1b}");
            if escape {
                end_tour();
            }
            // SAFETY: NSView's performKeyEquivalent: takes an NSEvent and returns BOOL.
            escape || unsafe { msg_send![super(self), performKeyEquivalent: event] }
        }
    }
);

/// Whether `window` is the tour's window.
pub(crate) fn is_tour_window(window: &NSWindow) -> bool {
    current()
        .and_then(|c| c.ivars().window.get().cloned())
        .is_some_and(|w| std::ptr::eq(&raw const *w, window))
}

/// Closes the tour window; `windowWillClose:` does the rest.
pub(crate) fn end_tour() {
    if let Some(window) = current().and_then(|c| c.ivars().window.get().cloned()) {
        window.close();
    }
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisTourController"]
    #[ivars = Ivars]
    pub(crate) struct TourController;

    unsafe impl NSObjectProtocol for TourController {}

    unsafe impl NSWindowDelegate for TourController {
        /// Opens the browser window (first launch) before the tour window is gone, so the app
        /// does not quit with its last window.
        #[unsafe(method(windowWillClose:))]
        fn window_will_close(&self, _notification: &NSNotification) {
            if self.ivars().ended.replace(true) {
                return;
            }
            if self.ivars().first.get() {
                if !crate::profile::is_temporary() {
                    mark_seen();
                }
                let url = self.ivars().url.take();
                crate::app::open_first_window(self.mtm(), url);
            }
            // Released after this callback returns.
            crate::agent::on_main(|| {
                TOUR.with(|t| t.replace(None));
            });
        }
    }

    impl TourController {
        #[unsafe(method(tourContinue:))]
        fn continue_action(&self, _sender: Option<&AnyObject>) {
            let next = self.ivars().step.get() + 1;
            if next < Step::ALL.len() {
                self.show_step(next);
            }
        }

        #[unsafe(method(tourBack:))]
        fn back_action(&self, _sender: Option<&AnyObject>) {
            let step = self.ivars().step.get();
            if step > 0 {
                self.show_step(step - 1);
            }
        }

        #[unsafe(method(tourEnd:))]
        fn end_action(&self, _sender: Option<&AnyObject>) {
            end_tour();
        }

        /// Radio buttons sharing an action act as one group; the choice is read when importing.
        #[unsafe(method(tourImportSourceChanged:))]
        fn import_source_changed(&self, _sender: Option<&AnyObject>) {}

        #[unsafe(method(tourImport:))]
        fn import_action(&self, _sender: Option<&AnyObject>) {
            self.start_import();
        }

        #[unsafe(method(tourOpenFullDiskAccess:))]
        fn open_full_disk_access(&self, _sender: Option<&AnyObject>) {
            crate::window::open_full_disk_access();
        }

        #[unsafe(method(tourThemeChanged:))]
        fn theme_changed(&self, sender: &NSPopUpButton) {
            if let Some(theme) = crate::window::Theme::from_tag(sender.selectedTag()) {
                crate::window::choose_theme(self.mtm(), theme);
                self.refresh_preview();
            }
        }

        #[unsafe(method(tourSearchEngineChanged:))]
        fn search_engine_changed(&self, sender: &NSPopUpButton) {
            if let Some(engine) = usize::try_from(sender.indexOfSelectedItem())
                .ok()
                .and_then(|i| noctis_core::SearchEngine::ALL.get(i))
            {
                crate::window::settings::save_search_engine(*engine);
                crate::window::shortcuts_changed();
                self.refresh_preview();
            }
        }

        #[unsafe(method(tourBlockingChanged:))]
        fn blocking_changed(&self, sender: &NSSwitch) {
            crate::content_blocker::set_enabled(is_on(sender));
            self.refresh_preview();
        }

        #[unsafe(method(tourCookieConsentChanged:))]
        fn cookie_consent_changed(&self, sender: &NSSwitch) {
            crate::window::cookie_consent::set_enabled(is_on(sender));
            self.refresh_preview();
        }

        #[unsafe(method(tourRegisterClient:))]
        fn register_client(&self, sender: &NSButton) {
            self.register_client_at(sender.tag());
        }

        #[unsafe(method(tourTerminalChanged:))]
        fn terminal_changed(&self, sender: &NSSwitch) {
            let on = is_on(sender);
            if on || crate::window::terminal_close::terminal_may_turn_off(self.mtm()) {
                crate::window::settings::set_terminal_enabled(on);
            } else {
                sender.setState(objc2_app_kit::NSControlStateValueOn);
            }
        }
    }
);

fn is_on(switch: &NSSwitch) -> bool {
    switch.state() == objc2_app_kit::NSControlStateValueOn
}

impl TourController {
    fn new(mtm: MainThreadMarker, launch: Launch) -> Retained<Self> {
        let ivars = Ivars::default();
        if let Launch::First { url } = launch {
            ivars.first.set(true);
            ivars.url.replace(url);
            // New users get the bottom terminal only if they turn it on in the tour. Settings are
            // shared with the real profile, so a temporary one leaves them alone.
            if !terminal_setting_saved() && !crate::profile::is_temporary() {
                crate::window::settings::set_terminal_enabled(false);
            }
        }
        let this = Self::alloc(mtm).set_ivars(ivars);
        // SAFETY: Initializes a freshly allocated object with ivars set via NSObject's init.
        unsafe { msg_send![super(this), init] }
    }

    fn build(&self) {
        let mtm = self.mtm();
        let window = crate::ui::make_panel_window(
            mtm,
            NSSize::new(WINDOW_WIDTH, WINDOW_HEIGHT),
            NSWindowStyleMask::Titled
                | NSWindowStyleMask::Closable
                | NSWindowStyleMask::FullSizeContentView,
            &tr!("tour-window-title"),
        );
        window.setTitlebarAppearsTransparent(true);
        window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
        window.setMovableByWindowBackground(true);
        // SAFETY: Reads an AppKit-defined constant.
        let dark = unsafe { NSAppearanceNameDarkAqua };
        window.setAppearance(NSAppearance::appearanceNamed(dark).as_deref());
        for button in [
            NSWindowButton::MiniaturizeButton,
            NSWindowButton::ZoomButton,
        ] {
            if let Some(button) = window.standardWindowButton(button) {
                button.setHidden(true);
            }
        }
        window.setDelegate(Some(ProtocolObject::from_ref(self)));

        // SAFETY: TourView is an NSView subclass that is usable after initWithFrame:.
        let root: Retained<TourView> = unsafe {
            msg_send![
                TourView::alloc(mtm),
                initWithFrame: NSRect::new(
                    NSPoint::new(0.0, 0.0),
                    NSSize::new(WINDOW_WIDTH, WINDOW_HEIGHT),
                )
            ]
        };
        window.setContentView(Some(&root));
        let _ = self.ivars().window.set(window.clone());

        if crate::swift_ui::enabled() && self.build_swift(&root) {
            detect_agents();
            self.show_step(debug_first_step());
            window.center();
            window.makeKeyAndOrderFront(None);
            window.makeFirstResponder(Some(&root));
            NSApplication::sharedApplication(mtm).activate();
            return;
        }
        self.make_dots(&root);
        let page_frame = NSRect::new(
            NSPoint::new(0.0, TOP_HEIGHT),
            NSSize::new(WINDOW_WIDTH, WINDOW_HEIGHT - TOP_HEIGHT - BOTTOM_HEIGHT),
        );
        let pages: Vec<Retained<NSView>> = Step::ALL
            .iter()
            .map(|step| {
                let page = pages::flipped_view(mtm, page_frame);
                self.fill_page(*step, &page);
                page.setHidden(true);
                root.addSubview(&page);
                Retained::into_super(page)
            })
            .collect();
        self.ivars().pages.replace(pages);
        self.make_bar(&root);
        detect_agents();

        self.show_step(debug_first_step());
        window.center();
        window.makeKeyAndOrderFront(None);
        window.makeFirstResponder(Some(&root));
        NSApplication::sharedApplication(mtm).activate();
    }

    fn fill_page(&self, step: Step, page: &NSView) {
        match step {
            Step::Welcome => self.welcome_page(page),
            Step::Import => self.import_page(page),
            Step::Appearance => self.appearance_page(page),
            Step::Agents => self.agents_page(page),
            Step::Done => self.done_page(page),
        }
    }

    fn make_dots(&self, root: &NSView) {
        let mtm = self.mtm();
        let count = Step::ALL.len();
        #[expect(clippy::cast_precision_loss, reason = "a handful of steps")]
        let width = count as f64 * DOT_SIZE + (count - 1) as f64 * DOT_SPACING;
        let view = NSView::initWithFrame(
            NSView::alloc(mtm),
            NSRect::new(
                NSPoint::new((WINDOW_WIDTH - width) / 2.0, DOT_CENTER_Y - DOT_SIZE / 2.0),
                NSSize::new(width, DOT_SIZE),
            ),
        );
        let dots: Vec<Retained<NSBox>> = (0..count)
            .map(|index| {
                #[expect(clippy::cast_precision_loss, reason = "a handful of steps")]
                let x = index as f64 * (DOT_SIZE + DOT_SPACING);
                let dot = pages::filled_box(
                    mtm,
                    NSRect::new(NSPoint::new(x, 0.0), NSSize::new(DOT_SIZE, DOT_SIZE)),
                    DOT_SIZE / 2.0,
                    &color::text(),
                );
                view.addSubview(&dot);
                dot
            })
            .collect();
        view.setAccessibilityElement(true);
        // SAFETY: Reads an AppKit-defined constant.
        view.setAccessibilityRole(Some(unsafe {
            objc2_app_kit::NSAccessibilityStaticTextRole
        }));
        root.addSubview(&view);
        self.ivars().dots.replace(dots);
        let _ = self.ivars().dots_view.set(view);
    }

    fn make_bar(&self, root: &NSView) {
        let mtm = self.mtm();
        let bar = NSView::initWithFrame(
            NSView::alloc(mtm),
            NSRect::new(
                NSPoint::new(0.0, WINDOW_HEIGHT - BOTTOM_HEIGHT),
                NSSize::new(WINDOW_WIDTH, BOTTOM_HEIGHT),
            ),
        );
        let button_y = (BOTTOM_HEIGHT - pages::BUTTON_HEIGHT) / 2.0;
        let frame = |x: f64| {
            NSRect::new(
                NSPoint::new(x, button_y),
                NSSize::new(BAR_BUTTON_WIDTH, pages::BUTTON_HEIGHT),
            )
        };
        let back = ui_button(
            mtm,
            ButtonKind::Normal,
            &tr!("tour-back"),
            self,
            sel!(tourBack:),
        );
        back.setFrame(frame(BAR_INSET));
        let next = ui_button(
            mtm,
            ButtonKind::Primary,
            &tr!("tour-continue"),
            self,
            sel!(tourContinue:),
        );
        next.setKeyEquivalent(&NSString::from_str("\r"));
        let next_x = WINDOW_WIDTH - BAR_INSET - BAR_BUTTON_WIDTH;
        next.setFrame(frame(next_x));
        let skip_title = if self.ivars().first.get() {
            tr!("tour-skip")
        } else {
            tr!("tour-close")
        };
        let skip = ui_button(mtm, ButtonKind::Normal, &skip_title, self, sel!(tourEnd:));
        skip.setFrame(frame(next_x - BAR_BUTTON_SPACING - BAR_BUTTON_WIDTH));
        for button in [&back, &skip, &next] {
            bar.addSubview(button);
        }
        root.addSubview(&bar);
        let _ = self.ivars().back.set(back);
        let _ = self.ivars().bar.set(bar);
    }

    fn show_step(&self, index: usize) {
        let ivars = self.ivars();
        let Some(step) = Step::ALL.get(index).copied() else {
            return;
        };
        let previous = ivars.step.replace(index);
        if ivars.swift.get().is_some() {
            self.update_swift();
            return;
        }
        let pages = ivars.pages.borrow();
        for (i, page) in pages.iter().enumerate() {
            page.setHidden(i != index);
        }
        if let Some(page) = pages.get(index)
            && previous != index
        {
            fade_in(page);
        }
        for (i, dot) in ivars.dots.borrow().iter().enumerate() {
            let alpha = if i == index { 1.0 } else { DOT_INACTIVE_ALPHA };
            dot.setFillColor(&crate::ui::with_alpha(&color::text(), alpha));
        }
        if let Some(view) = ivars.dots_view.get() {
            let label = tr!("tour-step", step = index + 1, count = Step::ALL.len());
            view.setAccessibilityLabel(Some(&NSString::from_str(&label)));
        }
        if let Some(bar) = ivars.bar.get() {
            bar.setHidden(!step.has_bar());
        }
        if let Some(back) = ivars.back.get() {
            back.setHidden(index <= 1);
        }
    }

    pub(crate) fn window(&self) -> Option<Retained<NSWindow>> {
        self.ivars().window.get().cloned()
    }
}

/// The step `NOCTIS_DEBUG_TOUR` names, or the welcome page.
fn debug_first_step() -> usize {
    std::env::var(DEBUG_TOUR_ENV)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

/// Whether "Use terminal" was ever saved (it is on when unset).
fn terminal_setting_saved() -> bool {
    crate::defaults::store()
        .objectForKey(&NSString::from_str("UseTerminal"))
        .is_some()
}

fn fade_in(view: &NSView) {
    let duration = animation_duration(STEP_FADE_DURATION);
    if duration <= 0.0 {
        return;
    }
    view.setAlphaValue(0.0);
    let target = view.retain();
    let changes = block2::RcBlock::new(move |context: std::ptr::NonNull<NSAnimationContext>| {
        // SAFETY: AppKit passes a context that is valid during the animation.
        let context = unsafe { context.as_ref() };
        context.setDuration(duration);
        let animator: Retained<NSView> = target.animator();
        animator.setAlphaValue(1.0);
    });
    NSAnimationContext::runAnimationGroup(&changes);
}

/// Finds the chat agents' programs off the main thread (it asks the login shell for PATH).
fn detect_agents() {
    std::thread::spawn(|| {
        let found: Vec<bool> = AgentKind::ALL
            .iter()
            .map(|kind| crate::agent::installed_program(*kind).is_some())
            .collect();
        crate::agent::on_main(move || {
            if let Some(controller) = current() {
                controller.show_agents_found(&found);
            }
        });
    });
}
