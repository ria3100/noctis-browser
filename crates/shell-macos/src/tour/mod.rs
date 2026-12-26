// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Introductory tour: welcome, import, appearance, agents and terminal, done.
//!
//! On first launch it is shown instead of the browser window, which opens when the tour ends.
//! It can be shown again from Settings and the Help menu. Every control writes the real setting
//! immediately, so leaving early keeps what was changed. The window is always dark.

mod swift;

use std::cell::{Cell, OnceCell, RefCell};

use noctis_agent::adapter::AgentKind;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameDarkAqua, NSApplication, NSEvent,
    NSResponder, NSView, NSWindow, NSWindowButton, NSWindowDelegate, NSWindowStyleMask,
    NSWindowTitleVisibility,
};
use objc2_foundation::{
    NSNotification, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString,
};
use url::Url;

/// Raise to show a revised tour once to everyone who saw an older one.
const TOUR_VERSION: isize = 1;

/// NSUserDefaults key: the last tour version seen.
const DEFAULTS_TOUR_VERSION: &str = "TourVersion";

/// Debug aid: shows the first-launch tour even with a temporary profile or after it was seen;
/// a number opens that step (0 is the welcome page).
const DEBUG_TOUR_ENV: &str = "NOCTIS_DEBUG_TOUR";

const WINDOW_WIDTH: f64 = 880.0;
const WINDOW_HEIGHT: f64 = 600.0;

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
    if !controller.build() {
        eprintln!("noctis: could not make the tour");
        TOUR.with(|t| t.replace(None));
        if controller.ivars().first.get() {
            let url = controller.ivars().url.take();
            crate::app::open_first_window(mtm, url);
        }
    }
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

#[derive(Default)]
pub(crate) struct Ivars {
    window: OnceCell<Retained<NSWindow>>,
    first: Cell<bool>,
    url: RefCell<Option<Url>>,
    step: Cell<usize>,
    sources: RefCell<Vec<noctis_storage::import::Source>>,
    /// Set once the window starts closing, so ending happens once.
    ended: Cell<bool>,
    /// The screen that shows the pages, and the state it is drawn from.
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
);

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

    /// Makes the window and shows it; false if its screen could not be made.
    fn build(&self) -> bool {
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

        if !self.build_swift(&root) {
            return false;
        }
        detect_agents();

        self.show_step(debug_first_step());
        window.center();
        window.makeKeyAndOrderFront(None);
        window.makeFirstResponder(Some(&root));
        NSApplication::sharedApplication(mtm).activate();
        true
    }

    fn show_step(&self, index: usize) {
        if index < Step::ALL.len() {
            self.ivars().step.set(index);
            self.update_swift();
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
