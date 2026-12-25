// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ⌃⇥ / ⌃⇧⇥: switches tabs in the window in most-recently-used order. While ⌃ is held a small
//! list is shown; releasing ⌃ switches to the selected tab, Esc cancels. Not while a terminal has
//! focus.

mod swift;

use std::cell::RefCell;
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSBox, NSBoxType, NSColor, NSEvent, NSEventMask, NSEventModifierFlags, NSEventType, NSFont,
    NSImageView, NSLayoutAttribute, NSLineBreakMode, NSStackView, NSTextField, NSTitlePosition,
    NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{NSArray, NSEdgeInsets, NSPoint, NSRect, NSSize, NSString};

use super::{TabId, WindowController};
use crate::terminal::TerminalView;
use crate::ui::FloatingGlass;
use crate::ui::tokens::{fill, radius, spacing, text};

const TAB_KEY_CODE: u16 = 48;
const ESCAPE_KEY_CODE: u16 = 53;
const WIDTH: f64 = 420.0;
const ROW_HEIGHT: f64 = 28.0;
const PADDING: f64 = spacing::STANDARD;
const CORNER_RADIUS: f64 = radius::PANEL;
const ROW_CORNER_RADIUS: f64 = radius::ROW;
/// Rows shown at once; the list scrolls to keep the selection visible.
const MAX_ROWS: usize = 12;

struct Switch {
    controller: Retained<WindowController>,
    /// Most recently used first.
    order: Vec<TabId>,
    index: usize,
    view: Option<Retained<NSView>>,
    /// The list in Swift (`NOCTIS_SWIFT_UI=1`), and its rows as made at the start.
    swift: Option<crate::swift_ui::SwiftView>,
    swift_rows: Vec<crate::swift_ui::contract::SwitcherRow>,
}

thread_local! {
    static SWITCH: RefCell<Option<Switch>> = const { RefCell::new(None) };
    static MONITOR: RefCell<Option<Retained<AnyObject>>> = const { RefCell::new(None) };
}

/// Installs the app-wide key monitor. Call once at launch.
pub(crate) fn install() {
    let handler = RcBlock::new(|event: NonNull<NSEvent>| -> *mut NSEvent {
        // SAFETY: AppKit passes a valid event.
        let event = unsafe { event.as_ref() };
        if handle(event) {
            std::ptr::null_mut()
        } else {
            std::ptr::from_ref(event).cast_mut()
        }
    });
    // SAFETY: The handler returns the event unchanged or nil, as the API requires.
    let monitor = unsafe {
        NSEvent::addLocalMonitorForEventsMatchingMask_handler(
            NSEventMask::KeyDown | NSEventMask::FlagsChanged,
            &handler,
        )
    };
    MONITOR.with_borrow_mut(|m| *m = monitor);
}

/// ⌃ without ⌘ or ⌥ (with or without ⇧).
fn is_switch_chord(flags: NSEventModifierFlags) -> bool {
    let other = NSEventModifierFlags::Command | NSEventModifierFlags::Option;
    flags.contains(NSEventModifierFlags::Control) && !flags.intersects(other)
}

/// A focused terminal gets ⌃⇥ itself.
fn starts_with(in_terminal: bool) -> bool {
    !in_terminal
}

/// Most recently used first.
fn by_recent_use<Id, At: Ord + Copy>(mut tabs: Vec<(Id, At)>) -> Vec<Id> {
    tabs.sort_by_key(|(_, last)| std::cmp::Reverse(*last));
    tabs.into_iter().map(|(id, _)| id).collect()
}

/// The next selection, wrapping at both ends; `len` is not zero.
fn stepped(index: usize, len: usize, backward: bool) -> usize {
    if backward {
        (index + len - 1) % len
    } else {
        (index + 1) % len
    }
}

/// The first row shown when the list scrolls to keep `index` visible.
fn first_shown(index: usize, len: usize) -> usize {
    index
        .saturating_sub(MAX_ROWS - 1)
        .min(len.saturating_sub(MAX_ROWS))
}

/// Returns whether the event was used.
fn handle(event: &NSEvent) -> bool {
    let flags = event.modifierFlags();
    let control = flags.contains(NSEventModifierFlags::Control);
    let active = SWITCH.with_borrow(Option::is_some);
    if event.r#type() == NSEventType::FlagsChanged {
        if active && !control {
            finish(true);
        }
        return false;
    }
    if active && event.keyCode() == ESCAPE_KEY_CODE {
        finish(false);
        return true;
    }
    if event.keyCode() != TAB_KEY_CODE || !is_switch_chord(flags) {
        return false;
    }
    let backward = flags.contains(NSEventModifierFlags::Shift);
    if active {
        step(backward);
        return true;
    }
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    let Some(window) = event.window(mtm) else {
        return false;
    };
    // A focused terminal gets the keys itself.
    let in_terminal = window
        .firstResponder()
        .is_some_and(|responder| responder.downcast_ref::<TerminalView>().is_some());
    if !starts_with(in_terminal) {
        return false;
    }
    let Some(controller) = super::controller_for_window(&window) else {
        return false;
    };
    start(controller, backward)
}

fn start(controller: Retained<WindowController>, backward: bool) -> bool {
    let tabs: Vec<(TabId, std::time::Instant)> = controller
        .ivars()
        .tabs
        .borrow()
        .iter()
        .filter(|t| !t.hidden)
        .map(|t| (t.id, t.last_active))
        .collect();
    if tabs.len() < 2 {
        return false;
    }
    let order = by_recent_use(tabs);
    // From the current tab (the first), so a quick press goes to the one used before it.
    let index = stepped(0, order.len(), backward);
    SWITCH.with_borrow_mut(|s| {
        *s = Some(Switch {
            controller,
            order,
            index,
            view: None,
            swift: None,
            swift_rows: Vec::new(),
        });
    });
    show();
    true
}

fn step(backward: bool) {
    SWITCH.with_borrow_mut(|s| {
        if let Some(s) = s {
            s.index = stepped(s.index, s.order.len(), backward);
        }
    });
    show();
}

fn finish(commit: bool) {
    let Some(switch) = SWITCH.with_borrow_mut(Option::take) else {
        return;
    };
    if let Some(view) = &switch.view {
        view.removeFromSuperview();
    }
    if let Some(swift) = &switch.swift {
        swift.view.removeFromSuperview();
    }
    if commit && let Some(&id) = switch.order.get(switch.index) {
        switch.controller.activate_tab(id);
    }
}

/// Replaces the list view with one for the current selection.
fn show() {
    if crate::swift_ui::enabled() {
        return swift::show();
    }
    SWITCH.with_borrow_mut(|s| {
        let Some(s) = s else { return };
        if let Some(view) = s.view.take() {
            view.removeFromSuperview();
        }
        let view = make_list(&s.controller, &s.order, s.index);
        if let Some(root) = s
            .controller
            .ivars()
            .window
            .get()
            .and_then(|w| w.contentView())
        {
            let page = s.controller.page_area();
            let size = view.frame().size;
            view.setFrameOrigin(NSPoint::new(
                page.origin.x + (page.size.width - size.width) / 2.0,
                page.origin.y + (page.size.height - size.height) / 2.0,
            ));
            root.addSubview(&view);
        }
        s.view = Some(view);
    });
}

fn make_list(controller: &WindowController, order: &[TabId], index: usize) -> Retained<NSView> {
    let mtm = controller.mtm();
    let first = first_shown(index, order.len());
    let shown = &order[first..order.len().min(first + MAX_ROWS)];
    let rows = u32::try_from(shown.len()).unwrap_or(u32::MAX);
    let height = ROW_HEIGHT * f64::from(rows) + PADDING * 2.0;
    let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(WIDTH, height));
    let glass = FloatingGlass::new(mtm, frame, CORNER_RADIUS);
    let content = NSView::initWithFrame(NSView::alloc(mtm), frame);
    glass.glass.setContentView(Some(&content));
    let tabs = controller.ivars().tabs.borrow();
    let rows: Vec<Retained<NSView>> = shown
        .iter()
        .enumerate()
        .filter_map(|(offset, id)| {
            let tab = tabs.iter().find(|t| t.id == *id)?;
            let icon = tab
                .favicon
                .clone()
                .unwrap_or_else(super::sidebar::default_favicon);
            Some(make_row(
                mtm,
                &icon,
                &super::sidebar_widgets::tab_title(tab),
                first + offset == index,
            ))
        })
        .collect();
    let stack = NSStackView::stackViewWithViews(&NSArray::from_retained_slice(&rows), mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    stack.setSpacing(0.0);
    stack.setEdgeInsets(NSEdgeInsets {
        top: PADDING,
        left: PADDING,
        bottom: PADDING,
        right: PADDING,
    });
    stack.setFrame(frame);
    content.addSubview(&stack);
    glass.refresh_theme();
    glass.view.clone()
}

fn make_row(
    mtm: MainThreadMarker,
    icon: &objc2_app_kit::NSImage,
    title: &str,
    selected: bool,
) -> Retained<NSView> {
    let row = NSBox::new(mtm);
    row.setBoxType(NSBoxType::Custom);
    row.setTitlePosition(NSTitlePosition::NoTitle);
    row.setBorderWidth(0.0);
    row.setCornerRadius(ROW_CORNER_RADIUS);
    row.setContentViewMargins(NSSize::new(0.0, 0.0));
    row.setFillColor(&*if selected {
        fill::color(fill::SELECTED)
    } else {
        NSColor::clearColor()
    });
    row.setTranslatesAutoresizingMaskIntoConstraints(false);
    row.widthAnchor()
        .constraintEqualToConstant(WIDTH - PADDING * 2.0)
        .setActive(true);
    row.heightAnchor()
        .constraintEqualToConstant(ROW_HEIGHT)
        .setActive(true);
    let image = NSImageView::imageViewWithImage(icon, mtm);
    let label = NSTextField::labelWithString(&NSString::from_str(title), mtm);
    label.setFont(Some(&NSFont::systemFontOfSize(text::body())));
    label.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    label.setContentCompressionResistancePriority_forOrientation(
        250.0,
        objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
    );
    let line = NSStackView::stackViewWithViews(
        &NSArray::from_retained_slice(&[
            Retained::into_super(Retained::into_super(image)),
            Retained::into_super(Retained::into_super(label)),
        ]),
        mtm,
    );
    line.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    line.setAlignment(NSLayoutAttribute::CenterY);
    line.setSpacing(spacing::STANDARD);
    line.setEdgeInsets(NSEdgeInsets {
        top: 0.0,
        left: spacing::STANDARD,
        bottom: 0.0,
        right: spacing::STANDARD,
    });
    line.setTranslatesAutoresizingMaskIntoConstraints(false);
    let content = row.contentView().expect("NSBox has a content view");
    content.addSubview(&line);
    for (a, b) in [
        (line.leadingAnchor(), content.leadingAnchor()),
        (line.trailingAnchor(), content.trailingAnchor()),
    ] {
        a.constraintEqualToAnchor(&b).setActive(true);
    }
    for (a, b) in [
        (line.topAnchor(), content.topAnchor()),
        (line.bottomAnchor(), content.bottomAnchor()),
    ] {
        a.constraintEqualToAnchor(&b).setActive(true);
    }
    Retained::into_super(row)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_are_ordered_by_recent_use_and_a_quick_press_goes_back() {
        let order = by_recent_use(vec![('a', 1), ('b', 3), ('c', 2)]);
        assert_eq!(order, ['b', 'c', 'a']);
        assert_eq!(order[stepped(0, order.len(), false)], 'c');
        assert_eq!(order[stepped(0, order.len(), true)], 'a');
    }

    #[test]
    fn the_selection_wraps() {
        assert_eq!(stepped(2, 3, false), 0);
        assert_eq!(stepped(0, 3, true), 2);
    }

    #[test]
    fn the_list_scrolls_past_the_rows_shown() {
        assert_eq!(first_shown(0, 30), 0);
        assert_eq!(first_shown(MAX_ROWS - 1, 30), 0);
        assert_eq!(first_shown(MAX_ROWS, 30), 1);
        assert_eq!(first_shown(29, 30), 30 - MAX_ROWS);
        assert_eq!(first_shown(2, 3), 0);
    }

    #[test]
    fn only_control_starts_a_switch_and_a_terminal_keeps_it() {
        let control = NSEventModifierFlags::Control;
        assert!(is_switch_chord(control));
        assert!(is_switch_chord(control | NSEventModifierFlags::Shift));
        assert!(!is_switch_chord(control | NSEventModifierFlags::Command));
        assert!(!is_switch_chord(control | NSEventModifierFlags::Option));
        assert!(!is_switch_chord(NSEventModifierFlags::Shift));
        assert!(starts_with(false));
        assert!(!starts_with(true));
    }
}
