// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Agent action confirmations shown at the top of the page they concern, alongside the
//! conversation's own prompt.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use objc2::rc::{Retained, Weak};
use objc2::{DefinedClass, MainThreadOnly, Message};
use objc2_app_kit::NSView;
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

use self::layout::{Arrangement, MARGIN, MAX_LINES, MAX_WIDTH, Measure, STACKED_MIN_WIDTH, Second};
use super::WindowController;
use crate::agent::SessionId;
use crate::swift_ui::SwiftView;

mod appkit;
mod layout;
mod swift;

/// Seconds the buttons ignore clicks after a confirmation appears in the bar, so a click meant
/// for the previous one (or for the page) cannot answer it unseen.
const INPUT_DELAY: f64 = 0.6;
const _: () = assert!(
    INPUT_DELAY >= 0.5,
    "a click meant for the page must not answer"
);

/// A confirmation waiting for an answer, for the tab the action targets.
struct Pending {
    tab: u64,
    session: SessionId,
    approval: String,
    text: String,
    /// Allowing records a site permission (no specific reason was given).
    per_site: bool,
}

thread_local! {
    static PENDING: RefCell<Vec<Pending>> = const { RefCell::new(Vec::new()) };
}

pub(crate) struct ApprovalBar {
    face: Face,
    /// The confirmation shown, which the buttons answer.
    shown: Rc<RefCell<Option<(SessionId, String)>>>,
    /// Its text.
    text: RefCell<String>,
    /// The wait before the buttons take a click.
    hold: InputHold,
    /// Counts the confirmations put in the bar, so the Swift bar can name the one it drew.
    confirmation: Cell<u64>,
    /// The second button read "Read in Agent Column" when last looked at.
    reading: Reading,
    /// Whether allowing records a site permission, for the shown confirmation.
    per_site: Cell<bool>,
    /// The bar cannot show the whole confirmation in the lines it has: the second button opens
    /// it in the agent column instead of allowing, so nothing is allowed unread.
    cut_off: Cell<bool>,
    /// Where the buttons were when last laid out: the bar's frame and arrangement.
    placed: Cell<(NSRect, Arrangement)>,
    arrangement: Cell<Arrangement>,
    /// Whether the Swift bar showed the whole text, when it last said.
    report: Cell<Option<swift::Report>>,
}

/// What draws the bar.
enum Face {
    AppKit(Box<appkit::Widgets>),
    Swift(SwiftView),
}

impl Face {
    fn view(&self) -> &NSView {
        match self {
            Self::AppKit(widgets) => &widgets.glass.view,
            Self::Swift(swift) => &swift.view,
        }
    }
}

/// Shows a confirmation on `tab`'s page until it is answered or withdrawn.
pub(crate) fn show(tab: u64, session: SessionId, approval: &str, text: String, per_site: bool) {
    PENDING.with(|pending| {
        pending.borrow_mut().push(Pending {
            tab,
            session,
            approval: approval.to_owned(),
            text,
            per_site,
        });
    });
    refresh_all();
}

/// The tab a pending confirmation is for.
pub(crate) fn pending_tab(session: SessionId, approval: &str) -> Option<u64> {
    PENDING.with(|pending| {
        pending
            .borrow()
            .iter()
            .find(|p| p.session == session && p.approval == approval)
            .map(|p| p.tab)
    })
}

/// Removes a confirmation once answered, expired or dropped.
pub(crate) fn hide(session: SessionId, approval: &str) {
    let removed = PENDING.with(|pending| {
        let mut pending = pending.borrow_mut();
        let before = pending.len();
        pending.retain(|p| !(p.session == session && p.approval == approval));
        pending.len() != before
    });
    if removed {
        refresh_all();
    }
}

fn refresh_all() {
    for controller in super::all_controllers() {
        controller.refresh_approval_bar();
    }
}

impl WindowController {
    fn approval_bar(&self) -> &ApprovalBar {
        self.ivars().approval_bar.get_or_init(|| {
            let face = match self.make_swift_approval_bar() {
                Some(swift) => Face::Swift(swift),
                None => Face::AppKit(Box::new(appkit::make(self.mtm(), self))),
            };
            if let Some(root) = self.ivars().window.get().and_then(|w| w.contentView()) {
                root.addSubview(face.view());
            }
            ApprovalBar::new(face)
        })
    }

    /// Shows the oldest confirmation for the active tab, if any.
    pub(crate) fn refresh_approval_bar(&self) {
        let active = self.active_tab().map(super::TabId::raw);
        let current = PENDING.with(|pending| {
            pending
                .borrow()
                .iter()
                .find(|p| Some(p.tab) == active)
                .map(|p| (p.session, p.approval.clone(), p.text.clone(), p.per_site))
        });
        if current.is_none() && self.ivars().approval_bar.get().is_none() {
            return;
        }
        let bar = self.approval_bar();
        let key = current
            .as_ref()
            .map(|(session, approval, ..)| (*session, approval.clone()));
        let changed = *bar.shown.borrow() != key;
        bar.shown.replace(key.clone());
        if changed && key.is_some() {
            bar.confirmation.set(bar.confirmation.get() + 1);
            bar.reading.forget();
            self.hold_approval_input();
        }
        if let Some((_, _, text, per_site)) = current {
            if let Face::AppKit(widgets) = &bar.face {
                let text = NSString::from_str(&text);
                widgets.label.setStringValue(&text);
                widgets.label.setToolTip(Some(&text));
                widgets.glass.refresh_theme();
            }
            bar.text.replace(text);
            bar.per_site.set(per_site);
            bar.face.view().setHidden(false);
            self.layout_approval_bar(self.page_area());
        } else {
            bar.face.view().setHidden(true);
            self.layout_find_bar(self.page_area());
        }
    }

    /// Where the bar is while it shows a confirmation.
    pub(super) fn approval_bar_frame(&self) -> Option<NSRect> {
        let bar = self.ivars().approval_bar.get()?;
        bar.shown.borrow().is_some().then(|| bar.placed.get().0)
    }

    pub(super) fn layout_approval_bar(&self, page: NSRect) {
        let Some(bar) = self.ivars().approval_bar.get() else {
            return;
        };
        let narrowest = match bar.face {
            Face::Swift(_) => STACKED_MIN_WIDTH,
            Face::AppKit(_) => 0.0,
        };
        let width = (page.size.width - MARGIN * 2.0).clamp(narrowest, MAX_WIDTH);
        let height = bar.fit(width);
        let mut x = page.origin.x + (page.size.width - width) / 2.0;
        // A bar wider than its page stays inside the window and in front of the columns beside
        // the page.
        if width > page.size.width
            && let Some(root) = self.ivars().window.get().and_then(|w| w.contentView())
        {
            x = x.min(root.bounds().size.width - width - MARGIN).max(MARGIN);
            bar.raise(&root);
        }
        let strip = self.responsive_bar_frame(page);
        let top = crate::find_bar::top_under(page, x, width, [strip, None]);
        let place = |height: f64| {
            let frame = NSRect::new(NSPoint::new(x, top - height), NSSize::new(width, height));
            bar.face.view().setFrame(frame);
            frame
        };
        let mut frame = place(height);
        if let Some(height) = bar.height_if_narrower() {
            frame = place(height);
        }
        let placed = (frame, bar.arrangement.get());
        // The buttons are somewhere else from here on, so a click on its way must not land.
        if bar.placed.replace(placed) != placed && bar.shown.borrow().is_some() {
            self.hold_approval_input();
        }
        self.wait_again_if_allow_appeared();
        self.update_swift_approval_bar();
        self.layout_find_bar(page);
    }

    /// Starts the wait before the bar's buttons take a click.
    fn hold_approval_input(&self) {
        let Some(bar) = self.ivars().approval_bar.get() else {
            return;
        };
        let this = Weak::from_retained(&self.retain());
        bar.hold_input(move || {
            if let Some(this) = this.load() {
                this.update_swift_approval_bar();
            }
        });
    }

    /// When the second button turns from reading into allowing, a click meant for reading must
    /// not allow, so the wait starts over.
    pub(super) fn wait_again_if_allow_appeared(&self) {
        let Some(bar) = self.ivars().approval_bar.get() else {
            return;
        };
        if bar.reading.ended(bar.is_reading()) {
            self.hold_approval_input();
            self.update_swift_approval_bar();
        }
    }

    pub(super) fn refresh_approval_bar_theme(&self) {
        if let Some(Face::AppKit(widgets)) = self.ivars().approval_bar.get().map(|bar| &bar.face) {
            widgets.glass.refresh_theme();
        }
    }

    /// The answer of an AppKit button.
    pub(super) fn answer_approval_bar(&self, allow: bool) {
        if self
            .ivars()
            .approval_bar
            .get()
            .is_none_or(|bar| !bar.hold.armed())
        {
            return;
        }
        let shown = self
            .ivars()
            .approval_bar
            .get()
            .and_then(|bar| bar.shown.borrow().clone());
        let cut_off = self
            .ivars()
            .approval_bar
            .get()
            .is_some_and(|bar| bar.cut_off.get());
        match shown {
            Some((session, _)) if allow && cut_off => crate::chat::reveal(session),
            Some((session, approval)) => {
                crate::agent::resolve_approval(session, &approval, allow);
            }
            None => {}
        }
    }
}

impl ApprovalBar {
    fn new(face: Face) -> Self {
        Self {
            face,
            shown: Rc::default(),
            text: RefCell::default(),
            hold: InputHold::default(),
            confirmation: Cell::new(0),
            reading: Reading::default(),
            per_site: Cell::new(false),
            cut_off: Cell::new(false),
            placed: Cell::default(),
            arrangement: Cell::default(),
            report: Cell::new(None),
        }
    }

    /// Puts the bar in front of the other views of `root`.
    fn raise(&self, root: &NSView) {
        let view = self.face.view();
        if root
            .subviews()
            .lastObject()
            .is_none_or(|front| !std::ptr::eq(Retained::as_ptr(&front), view))
        {
            root.addSubview(view);
        }
    }

    /// Whether the second button reads "Read in Agent Column", by either side's finding.
    fn is_reading(&self) -> bool {
        self.cut_off.get() || self.swift_finds_cut_off()
    }

    /// Fits the text in a bar of `width`, titling the AppKit bar's second button for whether it
    /// shows, and returns the bar's height.
    fn fit(&self, width: f64) -> f64 {
        let allow = Second::allow(self.per_site.get());
        let text = self.text.borrow();
        let fit = match &self.face {
            Face::AppKit(widgets) => {
                let fit = layout::fit(&**widgets, &text, allow, width, false);
                widgets.offer(if fit.cut_off { Second::Read } else { allow });
                widgets.label.setPreferredMaxLayoutWidth(fit.text_width);
                fit
            }
            Face::Swift(_) => layout::fit(&swift::Metrics, &text, allow, width, true),
        };
        self.cut_off.set(fit.cut_off);
        self.arrangement.set(fit.arrangement);
        fit.height
    }

    /// After layout: if the AppKit label ended up narrower than measured and the text no longer
    /// fits, sends it to the agent column too, and returns the height for that.
    fn height_if_narrower(&self) -> Option<f64> {
        let Face::AppKit(widgets) = &self.face else {
            return None;
        };
        let width = widgets.laid_out_text_width();
        if self.cut_off.get() || width <= 0.0 {
            return None;
        }
        let lines = widgets.lines(&self.text.borrow(), width);
        if lines <= MAX_LINES {
            return None;
        }
        self.cut_off.set(true);
        widgets.offer(Second::Read);
        Some(layout::height_for(&**widgets, MAX_LINES, width))
    }

    /// Disables the buttons for `INPUT_DELAY`, then enables them if nothing else was shown
    /// meanwhile.
    fn hold_input(&self, then: impl Fn() + 'static) {
        let buttons = match &self.face {
            Face::AppKit(widgets) => vec![widgets.deny.clone(), widgets.allow.clone()],
            Face::Swift(_) => Vec::new(),
        };
        for button in &buttons {
            button.setEnabled(false);
        }
        let hold = self.hold.clone();
        let wait = hold.restart();
        crate::cocoa::after(INPUT_DELAY, move || {
            if hold.end(wait) {
                for button in &buttons {
                    button.setEnabled(true);
                }
                then();
            }
        });
    }
}

/// Whether the second button read "Read in Agent Column" when last looked at.
#[derive(Default)]
struct Reading(Cell<bool>);

impl Reading {
    /// Forgets the last confirmation's button.
    fn forget(&self) {
        self.0.set(false);
    }

    /// Notes how the button reads now; `true` if it just turned from reading into allowing.
    fn ended(&self, reading: bool) -> bool {
        self.0.replace(reading) && !reading
    }
}

/// The wait for the confirmation now shown. Each confirmation put in the bar starts a new one,
/// also one that was there before, so an older timer cannot cut it short.
#[derive(Clone, Default)]
struct InputHold(Rc<Cell<(u64, bool)>>);

impl InputHold {
    /// Starts a wait and returns its number.
    fn restart(&self) -> u64 {
        let wait = self.0.get().0 + 1;
        self.0.set((wait, false));
        wait
    }

    fn armed(&self) -> bool {
        self.0.get().1
    }

    /// Ends wait `wait`; `false` if a later one has started.
    fn end(&self, wait: u64) -> bool {
        let current = self.0.get().0 == wait;
        if current {
            self.0.set((wait, true));
        }
        current
    }
}

#[cfg(test)]
mod tests {
    use super::{InputHold, Reading};

    #[test]
    fn the_wait_starts_over_only_when_reading_turns_into_allowing() {
        let button = Reading::default();
        assert!(!button.ended(false));
        assert!(!button.ended(true));
        assert!(!button.ended(true));
        assert!(button.ended(false));
        assert!(!button.ended(false));
        assert!(!button.ended(true));
        button.forget();
        assert!(!button.ended(false), "another confirmation waits anyway");
    }

    #[test]
    fn an_older_timer_does_not_end_a_later_wait() {
        let hold = InputHold::default();
        let first = hold.restart();
        hold.restart();
        let third = hold.restart();
        assert!(!hold.end(first));
        assert!(hold.end(third));
    }
}
