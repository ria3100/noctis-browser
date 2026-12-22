// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Strip along the top of the bottom terminal that switches between the current tab's terminal
//! ("Page") and the space's terminals. Items use the sidebar tab-row look.

use std::cell::{Cell, OnceCell};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::NSObjectProtocol;
use objc2::{AllocAnyThread, DefinedClass, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSBox, NSBoxType, NSButton, NSColor, NSEvent, NSFont, NSFontWeightRegular, NSImage,
    NSImageSymbolConfiguration, NSImageView, NSLayoutConstraint, NSLayoutConstraintOrientation,
    NSLineBreakMode, NSMenu, NSResponder, NSStackView, NSTextField, NSTitlePosition,
    NSTrackingArea, NSTrackingAreaOptions, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{NSObject, NSOperationQueue, NSRect, NSSize, NSString};

use super::WindowController;
use super::address_bar::ADDRESS_BAR_FILL_ALPHA;
use super::sidebar::{ACTIVE_ROW_DARK_FILL_ALPHA, FAVICON_SIZE, TAB_ROW_CORNER_RADIUS};
use crate::space::ColorStyle as _;
use crate::ui::{secondary_symbol_button, symbol_image};

pub(crate) const STRIP_HEIGHT: f64 = 24.0;

/// Point size of an item's × symbol.
const CLOSE_SYMBOL_SIZE: f64 = 10.0;

const STRIP_SPACING: f64 = 4.0;

const ITEM_PADDING: f64 = 8.0;

const ITEM_ICON_GAP: f64 = 6.0;

/// Gap between the title and the close-button/busy-dot slot.
const ITEM_ACCESSORY_GAP: f64 = 4.0;

/// Width of the close-button/busy-dot slot.
const ITEM_ACCESSORY_WIDTH: f64 = 16.0;

const ITEM_FONT_SIZE: f64 = 12.0;

const ITEM_TITLE_MAX_WIDTH: f64 = 180.0;

/// Tag of the "Page" item; space terminals use their 0-based index.
const TAB_TERMINAL_TAG: isize = -1;

#[derive(Default)]
pub(crate) struct StripItemIvars {
    /// `TAB_TERMINAL_TAG` or a space terminal index.
    tag: Cell<isize>,
    closable: Cell<bool>,
    hovered: Cell<bool>,
    /// A program inside reports progress; shows the busy dot.
    working: Cell<bool>,
    /// Shows the attention dot while not working.
    attention: Cell<bool>,
    close: OnceCell<Retained<NSButton>>,
    busy: OnceCell<Retained<NSBox>>,
    accessory_width: OnceCell<Retained<NSLayoutConstraint>>,
}

define_class!(
    #[unsafe(super(NSBox, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisTerminalStripItem"]
    #[ivars = StripItemIvars]
    pub(crate) struct StripItem;

    unsafe impl NSObjectProtocol for StripItem {}

    impl StripItem {
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {
            let Some(controller) = super::controller_for_view(self) else {
                return;
            };
            let selection = strip_selection(self.ivars().tag.get());
            // Switching rebuilds the strip and removes this item, so defer until mouse handling finishes.
            let block = RcBlock::new(move || controller.select_terminal(selection));
            // SAFETY: The main queue runs the block on the main thread, which is where we are.
            unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&block) };
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, _event: &NSEvent) {
            self.ivars().hovered.set(true);
            self.update_accessories();
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            self.ivars().hovered.set(false);
            self.update_accessories();
        }
    }
);

impl StripItem {
    /// Shows the close button while hovered, otherwise the busy dot while working.
    fn update_accessories(&self) {
        let ivars = self.ivars();
        let hovered = ivars.hovered.get() && ivars.closable.get();
        let working = !hovered && ivars.working.get();
        let attention = !hovered && !working && ivars.attention.get();
        if let Some(close) = ivars.close.get() {
            close.setHidden(!hovered);
        }
        if let Some(busy) = ivars.busy.get() {
            super::tab_activity::show_dot(
                busy,
                if working {
                    super::tab_activity::Dot::Busy
                } else if attention {
                    super::tab_activity::Dot::Attention
                } else {
                    super::tab_activity::Dot::Hidden
                },
            );
        }
        if let Some(width) = ivars.accessory_width.get() {
            width.setConstant(if ivars.closable.get() || working || attention {
                ITEM_ACCESSORY_WIDTH
            } else {
                0.0
            });
        }
    }

    fn set_activity(&self, spec: &ItemSpec) {
        let working_changed = self.ivars().working.replace(spec.working) != spec.working;
        let attention_changed = self.ivars().attention.replace(spec.attention) != spec.attention;
        let changed = working_changed || attention_changed;
        if changed {
            self.update_accessories();
        }
    }
}

fn strip_selection(tag: isize) -> Option<usize> {
    usize::try_from(tag).ok()
}

struct ItemSpec {
    tag: isize,
    icon: Option<Retained<NSImage>>,
    icon_tint: Option<Retained<NSColor>>,
    title: String,
    tooltip: String,
    selected: bool,
    working: bool,
    attention: bool,
}

impl WindowController {
    /// Called once when building the panel. Private windows have no spaces, so they get no strip.
    pub(crate) fn make_terminal_strip(&self, panel: &NSView) {
        if self.is_private() {
            return;
        }
        let strip = NSStackView::new(self.mtm());
        strip.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        strip.setSpacing(STRIP_SPACING);
        panel.addSubview(&strip);
        let _ = self.ivars().terminal_strip.set(strip);
        self.refresh_terminal_strip();
    }

    pub(crate) fn layout_terminal_strip(&self, frame: NSRect) -> bool {
        match self.ivars().terminal_strip.get() {
            Some(strip) => {
                strip.setFrame(frame);
                true
            }
            None => false,
        }
    }

    fn strip_items(&self) -> Vec<ItemSpec> {
        let Some(space_id) = self.terminal_space() else {
            return Vec::new();
        };
        let space = crate::space::get(&space_id);
        let space_name = space.as_ref().map_or_else(String::new, |s| s.name.clone());
        let (views, selected) = self
            .ivars()
            .space_terminals
            .borrow()
            .get(&space_id)
            .map_or((Vec::new(), None), |e| {
                (e.views.clone(), e.selected.filter(|_| e.open))
            });
        let (tab_title, tab_icon, tab_working, tab_attention) = self
            .panel_tab()
            .and_then(|owner| {
                let tabs = self.ivars().tabs.borrow();
                let tab = tabs.iter().find(|t| t.id == owner)?;
                Some((
                    tab.pending.as_ref().map_or_else(
                        || {
                            // SAFETY: Reads the web view's title on the main thread.
                            unsafe { tab.web_view.title() }
                                .map_or_else(String::new, |s| s.to_string())
                        },
                        |p| p.title.clone(),
                    ),
                    tab.favicon.clone(),
                    tab.terminal.as_ref().is_some_and(|v| v.is_working()),
                    tab.terminal.as_ref().is_some_and(|v| v.needs_attention()),
                ))
            })
            .unwrap_or_default();
        let mut items = Vec::new();
        // Without the bottom terminal only the space's terminals are listed.
        if super::settings::terminal_enabled() {
            items.push(ItemSpec {
                tag: TAB_TERMINAL_TAG,
                icon: Some(tab_icon.unwrap_or_else(super::sidebar::default_favicon)),
                icon_tint: None,
                title: tr!("terminal-strip-page"),
                tooltip: if tab_title.is_empty() {
                    tr!("terminal-strip-current-tab")
                } else {
                    tr!(
                        "terminal-strip-current-tab-named",
                        title = tab_title.as_str()
                    )
                },
                selected: selected.is_none(),
                working: tab_working,
                attention: tab_attention,
            });
        }
        let folder = space
            .as_ref()
            .and_then(|s| super::space_terminal::space_directory(&s.key));
        let count = views.len();
        for (index, view) in views.iter().enumerate() {
            items.push(ItemSpec {
                tag: isize::try_from(index).unwrap_or(isize::MAX),
                icon: space
                    .as_ref()
                    .and_then(|s| symbol_image(&s.symbol, &s.name))
                    .or_else(|| symbol_image("square.stack", &space_name)),
                icon_tint: space.as_ref().map(|s| s.color.color()),
                title: view.shell_title().unwrap_or_else(|| {
                    if count > 1 {
                        format!("{space_name} {}", index + 1)
                    } else {
                        space_name.clone()
                    }
                }),
                tooltip: view
                    .shell_directory()
                    .or_else(|| folder.clone())
                    .map_or_else(String::new, |f| f.display().to_string()),
                selected: selected == Some(index),
                working: view.is_working(),
                attention: view.needs_attention(),
            });
        }
        items
    }

    pub(crate) fn refresh_terminal_strip(&self) {
        let Some(strip) = self.ivars().terminal_strip.get() else {
            return;
        };
        for view in strip.arrangedSubviews() {
            strip.removeArrangedSubview(&view);
            view.removeFromSuperview();
        }
        if self.terminal_space().is_none() {
            return;
        }
        for spec in self.strip_items() {
            let item = self.make_strip_item(&spec);
            strip.addArrangedSubview(&item);
        }
        // Borderless, low-emphasis button like the sidebar header's "+".
        let add = secondary_symbol_button(
            self.mtm(),
            "plus",
            &tr!("terminal-strip-add"),
            self,
            sel!(newSpaceTerminal:),
        );
        add.setToolTip(Some(&NSString::from_str(&tr!("terminal-strip-add"))));
        add.widthAnchor()
            .constraintEqualToConstant(ITEM_ACCESSORY_WIDTH)
            .setActive(true);
        strip.addArrangedSubview(&add);
    }

    pub(crate) fn refresh_strip_busy(&self) {
        let Some(strip) = self.ivars().terminal_strip.get() else {
            return;
        };
        let items = self.strip_items();
        for view in strip.arrangedSubviews() {
            let Ok(item) = view.downcast::<StripItem>() else {
                continue;
            };
            let tag = item.ivars().tag.get();
            if let Some(spec) = items.iter().find(|s| s.tag == tag) {
                item.set_activity(spec);
            }
        }
    }

    fn make_strip_item(&self, spec: &ItemSpec) -> Retained<StripItem> {
        let mtm = self.mtm();
        let item = StripItem::alloc(mtm).set_ivars(StripItemIvars::default());
        // SAFETY: Calls NSBox's init exactly once on a freshly allocated instance.
        let item: Retained<StripItem> = unsafe { msg_send![super(item), init] };
        item.setBoxType(NSBoxType::Custom);
        item.setTitlePosition(NSTitlePosition::NoTitle);
        item.setBorderWidth(0.0);
        item.setCornerRadius(TAB_ROW_CORNER_RADIUS);
        item.setContentViewMargins(NSSize::new(0.0, 0.0));
        item.setFillColor(&*if spec.selected {
            crate::ui::label_fill_color(ADDRESS_BAR_FILL_ALPHA, ACTIVE_ROW_DARK_FILL_ALPHA)
        } else {
            NSColor::clearColor()
        });
        item.setTranslatesAutoresizingMaskIntoConstraints(false);
        item.setToolTip(Some(&NSString::from_str(&spec.tooltip)));
        item.ivars().tag.set(spec.tag);
        item.ivars().closable.set(spec.tag != TAB_TERMINAL_TAG);
        item.ivars().working.set(spec.working);
        item.ivars().attention.set(spec.attention);

        let icon = NSImageView::new(mtm);
        icon.setImage(spec.icon.as_deref());
        icon.setContentTintColor(spec.icon_tint.as_deref());
        icon.setTranslatesAutoresizingMaskIntoConstraints(false);
        let title = NSTextField::labelWithString(&NSString::from_str(&spec.title), mtm);
        title.setFont(Some(&NSFont::systemFontOfSize(ITEM_FONT_SIZE)));
        title.setTextColor(Some(&*if spec.selected {
            NSColor::labelColor()
        } else {
            NSColor::secondaryLabelColor()
        }));
        title.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        title.setContentCompressionResistancePriority_forOrientation(
            250.0,
            NSLayoutConstraintOrientation::Horizontal,
        );
        title.setTranslatesAutoresizingMaskIntoConstraints(false);
        let accessory = NSView::new(mtm);
        accessory.setTranslatesAutoresizingMaskIntoConstraints(false);
        let close = self.make_strip_close_button(spec.tag);
        accessory.addSubview(&close);
        let busy = super::tab_activity::make_busy_dot(&accessory, &close);

        let content = item.contentView().expect("NSBox has a content view");
        content.addSubview(&icon);
        content.addSubview(&title);
        content.addSubview(&accessory);
        let accessory_width = accessory
            .widthAnchor()
            .constraintEqualToConstant(ITEM_ACCESSORY_WIDTH);
        for constraint in [
            item.heightAnchor().constraintEqualToConstant(STRIP_HEIGHT),
            icon.leadingAnchor()
                .constraintEqualToAnchor_constant(&content.leadingAnchor(), ITEM_PADDING),
            icon.centerYAnchor()
                .constraintEqualToAnchor(&content.centerYAnchor()),
            icon.widthAnchor().constraintEqualToConstant(FAVICON_SIZE),
            icon.heightAnchor().constraintEqualToConstant(FAVICON_SIZE),
            title
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&icon.trailingAnchor(), ITEM_ICON_GAP),
            title
                .centerYAnchor()
                .constraintEqualToAnchor(&content.centerYAnchor()),
            title
                .widthAnchor()
                .constraintLessThanOrEqualToConstant(ITEM_TITLE_MAX_WIDTH),
            accessory
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&title.trailingAnchor(), ITEM_ACCESSORY_GAP),
            accessory
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&content.trailingAnchor(), -ITEM_PADDING / 2.0),
            accessory
                .topAnchor()
                .constraintEqualToAnchor(&content.topAnchor()),
            accessory
                .bottomAnchor()
                .constraintEqualToAnchor(&content.bottomAnchor()),
            accessory_width.clone(),
            close
                .centerXAnchor()
                .constraintEqualToAnchor(&accessory.centerXAnchor()),
            close
                .centerYAnchor()
                .constraintEqualToAnchor(&accessory.centerYAnchor()),
        ] {
            constraint.setActive(true);
        }
        let _ = item.ivars().close.set(close);
        let _ = item.ivars().busy.set(busy);
        let _ = item.ivars().accessory_width.set(accessory_width);
        item.update_accessories();

        self.attach_strip_item_events(&item, spec.tag);
        item
    }

    fn make_strip_close_button(&self, tag: isize) -> Retained<NSButton> {
        let close = secondary_symbol_button(
            self.mtm(),
            "xmark",
            &tr!("terminal-close"),
            self,
            sel!(closeSpaceTerminalButton:),
        );
        close.setSymbolConfiguration(Some(
            &NSImageSymbolConfiguration::configurationWithPointSize_weight(
                CLOSE_SYMBOL_SIZE,
                // SAFETY: Reads an immutable AppKit constant.
                unsafe { NSFontWeightRegular },
            ),
        ));
        close.setToolTip(Some(&NSString::from_str(&tr!("terminal-close"))));
        close.setTag(tag);
        close.setHidden(true);
        close
    }

    fn attach_strip_item_events(&self, item: &StripItem, tag: isize) {
        // SAFETY: The owner is the item itself, which also owns the tracking area, so it never outlives the owner.
        let tracking = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                NSRect::ZERO,
                NSTrackingAreaOptions::MouseEnteredAndExited
                    | NSTrackingAreaOptions::ActiveAlways
                    | NSTrackingAreaOptions::InVisibleRect,
                Some(item),
                None,
            )
        };
        item.addTrackingArea(&tracking);

        // Space terminals can also be closed from the context menu (or by exiting the shell).
        if tag != TAB_TERMINAL_TAG {
            let menu = NSMenu::new(self.mtm());
            let menu_item = crate::cocoa::menu_item(
                self.mtm(),
                &tr!("terminal-close"),
                Some(sel!(closeSpaceTerminal:)),
                "",
            );
            menu_item.setTag(tag);
            crate::cocoa::TargetAction::set_target_action(
                &*menu_item,
                self,
                sel!(closeSpaceTerminal:),
            );
            menu.addItem(&menu_item);
            // SAFETY: The item retains the menu; menu item targets (the controller) are weak.
            unsafe { item.setMenu(Some(&menu)) };
        }
    }
}
