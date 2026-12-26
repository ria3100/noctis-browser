// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Agent action confirmations shown at the top of the page they concern, alongside the
//! conversation's own prompt.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use objc2::rc::{Retained, Weak};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, sel};
use objc2_app_kit::{
    NSButton, NSFont, NSImageView, NSLayoutAttribute, NSLineBreakMode, NSStackView, NSTextField,
    NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{NSArray, NSEdgeInsets, NSPoint, NSRect, NSSize, NSString};

use super::WindowController;
use crate::agent::SessionId;
use crate::swift_ui::SwiftView;
use crate::ui::FloatingGlass;
use crate::ui::button::{Kind as ButtonKind, button as ui_button};
use crate::ui::tokens::{color, radius, spacing};

/// Height of the bar when its text fits on one line.
const HEIGHT: f64 = 40.0;
/// Lines of text the bar shows before it sends the confirmation to the agent column.
const MAX_LINES: usize = 3;
/// Lines of text of a stacked bar, which is narrow and can grow downward.
const STACKED_MAX_LINES: usize = 8;
/// Text width below which one row is too narrow, and the Swift bar stacks.
const STACK_TEXT_WIDTH: f64 = 240.0;
/// The stacked bar is no narrower than this, and reaches past a narrower page: in less, its
/// text and buttons cannot be read.
const STACKED_MIN_WIDTH: f64 = 200.0;
/// A stacked bar's space at the sides and bottom, and between its rows and buttons.
const STACK_INSET: f64 = spacing::STANDARD;
/// Height of a button in a stacked bar, and of each further line of a wrapped title.
const BUTTON_HEIGHT: f64 = 24.0;
const BUTTON_LINE: f64 = 17.0;
/// Room for the two sides measuring text a little differently.
const STACK_SLACK: f64 = 4.0;
/// Space above and below the text when it takes more than one line.
const TEXT_INSET: f64 = spacing::MEDIUM;
const MAX_WIDTH: f64 = 640.0;
/// Inset from the page's top edge and sides.
const MARGIN: f64 = spacing::MEDIUM;
const CORNER_RADIUS: f64 = radius::capsule(HEIGHT);
const SYMBOL: &str = "hand.raised.fill";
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

mod swift;

thread_local! {
    static PENDING: RefCell<Vec<Pending>> = const { RefCell::new(Vec::new()) };
}

pub(crate) struct ApprovalBar {
    glass: FloatingGlass,
    icon: Retained<NSImageView>,
    label: Retained<NSTextField>,
    deny: Retained<NSButton>,
    allow: Retained<NSButton>,
    /// The confirmation shown, which the buttons answer.
    shown: Rc<RefCell<Option<(SessionId, String)>>>,
    /// The wait before the buttons take a click.
    hold: InputHold,
    /// Counts the confirmations put in the bar, so the Swift bar can name the one it drew.
    confirmation: Cell<u64>,
    /// The second button read "Read in Agent Column" when last looked at.
    reading: Reading,
    /// Whether allowing records a site permission, for the shown confirmation.
    per_site: Cell<bool>,
    /// The label cannot show the whole confirmation in `MAX_LINES` lines: the second button
    /// opens it in the agent column instead of allowing, so nothing is allowed unread.
    cut_off: Cell<bool>,
    /// Where the buttons were when last laid out: the bar's frame and arrangement.
    placed: Cell<(NSRect, Arrangement)>,
    arrangement: Cell<Arrangement>,
    /// Drawn instead of the AppKit bar, which stays hidden and only measures the text.
    swift: Option<SwiftView>,
    /// Whether the Swift bar showed the whole text, when it last said.
    report: Cell<Option<swift::Report>>,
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
            let mut bar = make(self.mtm(), self);
            bar.swift = self.make_swift_approval_bar();
            if let Some(root) = self.ivars().window.get().and_then(|w| w.contentView()) {
                root.addSubview(&bar.glass.view);
                if let Some(swift) = &bar.swift {
                    root.addSubview(&swift.view);
                }
            }
            bar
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
            bar.label.setStringValue(&NSString::from_str(&text));
            bar.label.setToolTip(Some(&NSString::from_str(&text)));
            bar.per_site.set(per_site);
            bar.glass.refresh_theme();
            bar.set_hidden(false);
            self.layout_approval_bar(self.page_area());
        } else {
            bar.set_hidden(true);
            self.layout_find_bar(self.page_area());
        }
    }

    /// Where the bar is while it shows a confirmation.
    pub(super) fn approval_bar_frame(&self) -> Option<NSRect> {
        let bar = self.ivars().approval_bar.get()?;
        bar.shown.borrow().is_some().then(|| bar.glass.view.frame())
    }

    pub(super) fn layout_approval_bar(&self, page: NSRect) {
        let Some(bar) = self.ivars().approval_bar.get() else {
            return;
        };
        let narrowest = if bar.swift.is_some() {
            STACKED_MIN_WIDTH
        } else {
            0.0
        };
        let width = (page.size.width - MARGIN * 2.0).clamp(narrowest, MAX_WIDTH);
        let height = bar.fit_label(width);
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
            bar.glass.view.setFrame(NSRect::new(
                NSPoint::new(x, top - height),
                NSSize::new(width, height),
            ));
            if let Some(swift) = &bar.swift {
                swift.view.setFrame(bar.glass.view.frame());
            }
        };
        place(height);
        if !bar.arrangement.get().stacked && bar.check_fit() {
            let lines = bar.lines_at(bar.label.frame().size.width).min(MAX_LINES);
            place(bar.height_for(lines, bar.label.frame().size.width));
        }
        let placed = (bar.glass.view.frame(), bar.arrangement.get());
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
        if let Some(bar) = self.ivars().approval_bar.get() {
            bar.glass.refresh_theme();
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
    /// Puts the bar in front of the other views of `root`.
    fn raise(&self, root: &NSView) {
        let view = self
            .swift
            .as_ref()
            .map_or(&*self.glass.view, |swift| &*swift.view);
        if root
            .subviews()
            .lastObject()
            .is_none_or(|front| !std::ptr::eq(objc2::rc::Retained::as_ptr(&front), view))
        {
            root.addSubview(view);
        }
    }

    /// Whether the second button reads "Read in Agent Column", by either side's finding.
    fn is_reading(&self) -> bool {
        self.cut_off.get() || self.swift_finds_cut_off()
    }

    fn set_hidden(&self, hidden: bool) {
        match &self.swift {
            Some(swift) => swift.view.setHidden(hidden),
            None => self.glass.view.setHidden(hidden),
        }
    }

    /// Wraps the text to the room the bar of `width` leaves it, titles the second button for
    /// whether it fits in `MAX_LINES` lines, and returns the bar's height.
    fn fit_label(&self, width: f64) -> f64 {
        let allow_title = if self.per_site.get() {
            tr!("agent-approval-allow-site")
        } else {
            tr!("agent-approval-allow-once")
        };
        self.allow.setTitle(&NSString::from_str(&allow_title));
        self.arrangement.set(Arrangement::default());
        if self.swift.is_some() && self.text_width(width) < STACK_TEXT_WIDTH {
            return self.fit_stacked(width);
        }
        let mut lines = self.lines_at(self.text_width(width));
        let cut_off = lines > MAX_LINES;
        self.cut_off.set(cut_off);
        if cut_off {
            self.allow
                .setTitle(&NSString::from_str(&tr!("agent-approval-read-in-column")));
            lines = MAX_LINES;
        }
        let text_width = self.text_width(width);
        self.label.setPreferredMaxLayoutWidth(text_width);
        self.height_for(lines, text_width)
    }

    /// As `fit_label`, for text above the buttons. Only the Swift bar is drawn this way.
    fn fit_stacked(&self, width: f64) -> f64 {
        let inner = (width - STACK_INSET * 2.0).max(1.0);
        let text_width = (inner - self.icon.fittingSize().width - spacing::STANDARD).max(1.0);
        let allow = self.allow.title();
        let allow_width = self.allow.fittingSize().width;
        self.allow
            .setTitle(&NSString::from_str(&tr!("agent-approval-read-in-column")));
        let read_width = self.allow.fittingSize().width;
        let lines = self.lines_at(text_width);
        let cut_off = lines > STACKED_MAX_LINES;
        self.cut_off.set(cut_off);
        if !cut_off {
            self.allow.setTitle(&allow);
        }
        // Either title may show: the Swift bar offers reading if it finds the text cut off.
        let (column, buttons) = stack_buttons(
            inner,
            self.deny.fittingSize().width,
            allow_width.max(read_width),
        );
        self.arrangement.set(Arrangement {
            stacked: true,
            column,
        });
        #[expect(
            clippy::cast_precision_loss,
            reason = "at most STACKED_MAX_LINES lines"
        )]
        let text = self.line_height(text_width) * lines.min(STACKED_MAX_LINES) as f64;
        (TEXT_INSET + text + spacing::STANDARD + buttons + STACK_INSET + STACK_SLACK).ceil()
    }

    /// The bar's height for `lines` lines of text at `width`.
    fn height_for(&self, lines: usize, width: f64) -> f64 {
        if lines <= 1 {
            return HEIGHT;
        }
        #[expect(clippy::cast_precision_loss, reason = "at most MAX_LINES lines")]
        let text = self.line_height(width) * lines.min(MAX_LINES) as f64;
        (text + TEXT_INSET * 2.0).max(HEIGHT)
    }

    /// The width left for the text in a bar of `width`.
    fn text_width(&self, width: f64) -> f64 {
        let others = self.icon.fittingSize().width
            + self.deny.fittingSize().width
            + self.allow.fittingSize().width;
        (width - spacing::MEDIUM - spacing::STANDARD - spacing::STANDARD * 3.0 - others).max(1.0)
    }

    /// Lines the text takes when wrapped at `width`, line breaks included.
    fn lines_at(&self, width: f64) -> usize {
        let text = self.measured_height(&self.label.stringValue().to_string(), width);
        let line = self.measured_height("X", width).max(1.0);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a small positive count"
        )]
        let lines = (text / line).round().max(1.0) as usize;
        lines
    }

    /// Height of one line of the label's text.
    fn line_height(&self, width: f64) -> f64 {
        self.measured_height("X", width).max(1.0)
    }

    /// Height of `text` in the label's font wrapped at `width`, with no limit on lines.
    fn measured_height(&self, text: &str, width: f64) -> f64 {
        let probe =
            NSTextField::wrappingLabelWithString(&NSString::from_str(text), self.label.mtm());
        probe.setFont(self.label.font().as_deref());
        probe.cell().map_or(0.0, |cell| {
            cell.cellSizeForBounds(NSRect::new(
                NSPoint::new(0.0, 0.0),
                NSSize::new(width, 1.0e6),
            ))
            .height
        })
    }

    /// After layout: if the label ended up narrower than measured and the text no longer fits,
    /// sends it to the agent column too.
    fn check_fit(&self) -> bool {
        self.glass.view.layoutSubtreeIfNeeded();
        let width = self.label.frame().size.width;
        if self.cut_off.get() || width <= 0.0 || self.lines_at(width) <= MAX_LINES {
            return false;
        }
        self.cut_off.set(true);
        self.allow
            .setTitle(&NSString::from_str(&tr!("agent-approval-read-in-column")));
        true
    }

    /// Disables the buttons for `INPUT_DELAY`, then enables them if nothing else was shown
    /// meanwhile.
    fn hold_input(&self, then: impl Fn() + 'static) {
        for button in [&self.deny, &self.allow] {
            button.setEnabled(false);
        }
        let (deny, allow, hold) = (self.deny.clone(), self.allow.clone(), self.hold.clone());
        let wait = hold.restart();
        crate::cocoa::after(INPUT_DELAY, move || {
            if hold.end(wait) {
                deny.setEnabled(true);
                allow.setEnabled(true);
                then();
            }
        });
    }
}

/// How the bar's text and buttons are laid out.
#[derive(Clone, Copy, Default, PartialEq)]
struct Arrangement {
    stacked: bool,
    column: bool,
}

/// Whether buttons `deny` and `other` wide must go one above the other in `inner`, and the height
/// they take. A title wider than that wraps.
fn stack_buttons(inner: f64, deny: f64, other: f64) -> (bool, f64) {
    if deny + spacing::STANDARD + other <= inner {
        return (false, BUTTON_HEIGHT);
    }
    let room = (inner - spacing::MEDIUM * 2.0).max(1.0);
    let height = |width: f64| {
        let lines = ((width - spacing::MEDIUM * 2.0) / room).ceil().max(1.0);
        BUTTON_HEIGHT + (lines - 1.0) * BUTTON_LINE
    };
    (true, height(deny) + spacing::STANDARD + height(other))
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

fn make(mtm: MainThreadMarker, target: &WindowController) -> ApprovalBar {
    let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(MAX_WIDTH, HEIGHT));
    let glass = FloatingGlass::new(mtm, frame, CORNER_RADIUS);
    let content = NSView::initWithFrame(NSView::alloc(mtm), frame);
    glass.glass.setContentView(Some(&content));

    let icon = NSImageView::new(mtm);
    icon.setImage(crate::ui::symbol_image(SYMBOL, &tr!("window-agent-approval-title")).as_deref());
    icon.setContentTintColor(Some(&color::warning()));
    let label = NSTextField::labelWithString(&NSString::from_str(""), mtm);
    label.setFont(Some(&NSFont::systemFontOfSize(
        NSFont::smallSystemFontSize(),
    )));
    label.setLineBreakMode(NSLineBreakMode::ByWordWrapping);
    label.setUsesSingleLineMode(false);
    label.setMaximumNumberOfLines(isize::try_from(MAX_LINES).unwrap_or(isize::MAX));
    if let Some(cell) = label.cell() {
        cell.setWraps(true);
        cell.setTruncatesLastVisibleLine(true);
    }
    label.setContentCompressionResistancePriority_forOrientation(
        250.0,
        objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
    );
    // The text takes the room the buttons leave, so they stay at the trailing end.
    label.setContentHuggingPriority_forOrientation(
        1.0,
        objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
    );
    let deny = ui_button(
        mtm,
        ButtonKind::Normal,
        &tr!("agent-approval-deny"),
        target,
        sel!(denyAgentApproval:),
    );
    let allow = ui_button(
        mtm,
        ButtonKind::Primary,
        "",
        target,
        sel!(allowAgentApproval:),
    );
    let views: [Retained<NSView>; 4] = [
        Retained::into_super(Retained::into_super(icon.clone())),
        Retained::into_super(Retained::into_super(label.clone())),
        Retained::into_super(Retained::into_super(deny.clone())),
        Retained::into_super(Retained::into_super(allow.clone())),
    ];
    let stack = NSStackView::stackViewWithViews(&NSArray::from_retained_slice(&views), mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    stack.setAlignment(NSLayoutAttribute::CenterY);
    stack.setSpacing(spacing::STANDARD);
    stack.setEdgeInsets(NSEdgeInsets {
        top: 0.0,
        left: spacing::MEDIUM,
        bottom: 0.0,
        right: spacing::STANDARD,
    });
    stack.setTranslatesAutoresizingMaskIntoConstraints(false);
    content.addSubview(&stack);
    for (a, b) in [
        (stack.leadingAnchor(), content.leadingAnchor()),
        (stack.trailingAnchor(), content.trailingAnchor()),
    ] {
        a.constraintEqualToAnchor(&b).setActive(true);
    }
    stack
        .centerYAnchor()
        .constraintEqualToAnchor(&content.centerYAnchor())
        .setActive(true);
    glass.view.setHidden(true);
    ApprovalBar {
        glass,
        icon,
        label,
        deny,
        allow,
        shown: Rc::new(RefCell::new(None)),
        hold: InputHold::default(),
        confirmation: Cell::new(0),
        reading: Reading::default(),
        per_site: Cell::new(false),
        cut_off: Cell::new(false),
        placed: Cell::default(),
        arrangement: Cell::default(),
        swift: None,
        report: Cell::new(None),
    }
}

#[cfg(test)]
mod tests {
    use super::{BUTTON_HEIGHT, InputHold, Reading, stack_buttons};

    #[test]
    fn stacked_buttons_go_one_above_the_other_only_when_they_do_not_fit_in_a_row() {
        assert_eq!(stack_buttons(300.0, 90.0, 150.0), (false, BUTTON_HEIGHT));
        let (column, height) = stack_buttons(220.0, 90.0, 150.0);
        assert!(column);
        assert!(height > BUTTON_HEIGHT * 2.0);
        let (_, wrapped) = stack_buttons(150.0, 90.0, 200.0);
        assert!(
            wrapped > height,
            "a title wider than the bar takes two lines"
        );
    }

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
