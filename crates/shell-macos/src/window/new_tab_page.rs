// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! New tab page, overlaid on tabs that have nothing loaded.
//!
//! A search field (default engine; URLs also accepted) above a grid of the space's shortcuts. Built from
//! AppKit views rather than a web page so pages cannot reach it.

use std::cell::{Cell, OnceCell, RefCell};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{Bool, Sel};
use objc2::{
    AllocAnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel,
};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSBezierPath, NSBox, NSBoxType, NSButton,
    NSCellImagePosition, NSColor, NSControl, NSEvent, NSFocusRingType, NSFont, NSImage,
    NSImageScaling, NSImageView, NSLineBreakMode, NSMenu, NSResponder, NSTextField,
    NSTitlePosition, NSTrackingArea, NSTrackingAreaOptions, NSView, NSVisualEffectView,
};
use objc2_foundation::{NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString};

use crate::cocoa::{TargetAction, WebViewExt, menu_item};
use crate::shortcuts::{self, MAX_SHORTCUTS, Shortcut};
use crate::space::SpaceId;
use crate::ui::tokens::{fill, radius, spacing, text};
use crate::ui::{FlippedView, symbol_image};
use crate::window::{WindowController, all_controllers, controller_for_view};

/// Search field size, in points.
const SEARCH_MAX_WIDTH: f64 = 560.0;
const SEARCH_HEIGHT: f64 = 46.0;

const SEARCH_FONT_SIZE: f64 = text::HEADING;

/// Search field fill and border alpha, relative to the label color.
const SEARCH_FILL_ALPHA: f64 = 0.06;
const SEARCH_BORDER_ALPHA: f64 = fill::BORDER;

/// Shortcut tile size and gap, in points.
const TILE_WIDTH: f64 = 104.0;
const TILE_HEIGHT: f64 = 100.0;
const TILE_GAP: f64 = spacing::STANDARD;

const TILE_COLUMNS: usize = 5;

/// Icon circle size and the favicon size inside it, in points.
const TILE_ICON_SIZE: f64 = 48.0;
const TILE_FAVICON_SIZE: f64 = 26.0;

/// Icon circle and hover background alpha (relative to the label color), and corner radius.
const TILE_ICON_FILL_ALPHA: f64 = 0.08;
const TILE_HOVER_ALPHA: f64 = 0.07;
const TILE_CORNER_RADIUS: f64 = radius::PANEL;

/// Gap between the search field and the shortcuts, in points.
const SEARCH_TO_GRID: f64 = 36.0;

/// Top of the content as a fraction of the page height.
const CONTENT_TOP_RATIO: f64 = 0.28;

/// Distinguishes the add button from shortcut indices.
const ADD_TAG: isize = -1;

#[derive(Default)]
pub(crate) struct NewTabPageIvars {
    root: OnceCell<Retained<NSVisualEffectView>>,
    content: OnceCell<Retained<FlippedView>>,
    search_box: OnceCell<Retained<NSBox>>,
    search_icon: OnceCell<Retained<NSImageView>>,
    field: OnceCell<Retained<NSTextField>>,
    grid: OnceCell<Retained<FlippedView>>,
    /// `None` in private windows, which show no shortcuts.
    space: RefCell<Option<SpaceId>>,
    /// Number of shortcuts, excluding the add button.
    count: Cell<usize>,
}

define_class!(
    /// Target of the page's buttons and search field.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisNewTabPage"]
    #[ivars = NewTabPageIvars]
    pub(crate) struct NewTabPage;

    impl NewTabPage {
        #[unsafe(method(search:))]
        fn search(&self, sender: &NSTextField) {
            let text = sender.stringValue().to_string();
            if let Some(location) = super::settings_window::parse_settings_url(&text)
                && let Some(controller) = controller_for_view(self.view())
            {
                sender.setStringValue(&NSString::from_str(""));
                controller.open_settings_location(&location);
                return;
            }
            if let Some(url) = noctis_core::resolve_location(&text, crate::window::search_engine())
                && let Some(controller) = controller_for_view(self.view())
            {
                sender.setStringValue(&NSString::from_str(""));
                controller.open_from_new_tab_page(&url);
            }
        }

        #[unsafe(method(openShortcut:))]
        fn open_shortcut(&self, sender: &NSButton) {
            let tag = sender.tag();
            if tag == ADD_TAG {
                self.edit(None);
                return;
            }
            let Some(space) = self.ivars().space.borrow().clone() else {
                return;
            };
            let Some(shortcut) = usize::try_from(tag)
                .ok()
                .and_then(|index| shortcuts::list(&space).into_iter().nth(index))
            else {
                return;
            };
            if let Ok(url) = url::Url::parse(&shortcut.url)
                && let Some(controller) = controller_for_view(self.view())
            {
                controller.open_from_new_tab_page(&url);
            }
        }

        #[unsafe(method(editShortcut:))]
        fn edit_shortcut(&self, sender: &objc2_app_kit::NSMenuItem) {
            if let Some((_, index)) = self.menu_shortcut(sender) {
                self.edit(Some(index));
            }
        }

        #[unsafe(method(removeShortcut:))]
        fn remove_shortcut(&self, sender: &objc2_app_kit::NSMenuItem) {
            if let Some((space, index)) = self.menu_shortcut(sender) {
                shortcuts::remove(&space, index);
            }
        }
    }

    unsafe impl NSObjectProtocol for NewTabPage {}
);

impl NewTabPage {
    pub(crate) fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this: Retained<Self> = {
            let this = Self::alloc(mtm).set_ivars(NewTabPageIvars::default());
            // SAFETY: Calls NSObject's `init`.
            unsafe { msg_send![super(this), init] }
        };
        this.build();
        this
    }

    pub(crate) fn view(&self) -> &NSVisualEffectView {
        self.ivars().root.get().expect("built in new")
    }

    fn build(&self) {
        let mtm = self.mtm();
        // Same backdrop as the chat column: tinted desktop blur whose density follows the window's active state.
        let root = crate::ui::chrome_backdrop(mtm);
        crate::ui::round_corners(&root, radius::PANEL);
        let content = flipped_view(mtm);
        content.setAutoresizingMask(
            objc2_app_kit::NSAutoresizingMaskOptions::ViewWidthSizable
                | objc2_app_kit::NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        root.addSubview(&content);

        let search_box = NSBox::new(mtm);
        search_box.setBoxType(NSBoxType::Custom);
        search_box.setTitlePosition(NSTitlePosition::NoTitle);
        search_box.setBorderWidth(1.0);
        search_box.setCornerRadius(SEARCH_HEIGHT / 2.0);
        search_box.setFillColor(&NSColor::labelColor().colorWithAlphaComponent(SEARCH_FILL_ALPHA));
        search_box
            .setBorderColor(&NSColor::labelColor().colorWithAlphaComponent(SEARCH_BORDER_ALPHA));
        content.addSubview(&search_box);

        let search_icon = NSImageView::new(mtm);
        search_icon.setImage(symbol_image("magnifyingglass", &tr!("window-search")).as_deref());
        search_icon.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
        search_icon.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
        content.addSubview(&search_icon);

        let field = NSTextField::new(mtm);
        field.setBezeled(false);
        field.setDrawsBackground(false);
        field.setFocusRingType(NSFocusRingType::None);
        field.setFont(Some(&NSFont::systemFontOfSize(SEARCH_FONT_SIZE)));
        field.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        field.cell().inspect(|cell| cell.setScrollable(true));
        field.set_target_action(self, sel!(search:));
        content.addSubview(&field);

        let grid = flipped_view(mtm);
        content.addSubview(&grid);

        let ivars = self.ivars();
        let _ = ivars.root.set(root);
        let _ = ivars.content.set(content);
        let _ = ivars.search_box.set(search_box);
        let _ = ivars.search_icon.set(search_icon);
        let _ = ivars.field.set(field);
        let _ = ivars.grid.set(grid);
    }

    /// Rebuilds the shortcuts for `space`; `None` shows none.
    pub(crate) fn show_space(&self, space: Option<&SpaceId>) {
        self.ivars().space.replace(space.cloned());
        self.rebuild();
    }

    fn rebuild(&self) {
        let ivars = self.ivars();
        if let Some(field) = ivars.field.get() {
            field.setPlaceholderString(Some(&NSString::from_str(&tr!(
                "window-new-tab-page-placeholder",
                engine = crate::window::search_engine().name()
            ))));
        }
        let Some(grid) = ivars.grid.get() else {
            return;
        };
        for view in grid.subviews() {
            view.removeFromSuperview();
        }
        let space = ivars.space.borrow().clone();
        let Some(space) = space else {
            ivars.count.set(0);
            self.layout();
            return;
        };
        let list = shortcuts::list(&space);
        ivars.count.set(list.len());
        for (index, shortcut) in list.iter().enumerate() {
            let tile = self.make_tile(
                &shortcut.title,
                &shortcut_icon(shortcut),
                isize::try_from(index).unwrap_or(0),
            );
            tile.setToolTip(Some(&NSString::from_str(&shortcut.url)));
            // SAFETY: The button retains the menu; its items target this page, which outlives the button.
            unsafe { tile.setMenu(Some(&self.tile_menu(index, &shortcut.url))) };
            grid.addSubview(&tile);
        }
        if list.len() < MAX_SHORTCUTS {
            let icon = composed_icon(None, "plus");
            let tile = self.make_tile(&tr!("window-new-tab-page-add-shortcut"), &icon, ADD_TAG);
            grid.addSubview(&tile);
        }
        self.layout();
    }

    fn make_tile(&self, title: &str, icon: &NSImage, tag: isize) -> Retained<TileButton> {
        let button = TileButton::new(self.mtm());
        button.setTitle(&NSString::from_str(title));
        button.setImage(Some(icon));
        button.setImagePosition(NSCellImagePosition::ImageAbove);
        button.setFont(Some(&NSFont::systemFontOfSize(
            NSFont::smallSystemFontSize(),
        )));
        button.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        button.setTag(tag);
        button.set_target_action(self, sel!(openShortcut:));
        button
    }

    /// Items carry the shortcut's index as their tag and its URL as their representedObject.
    fn tile_menu(&self, index: usize, url: &str) -> Retained<NSMenu> {
        let mtm = self.mtm();
        let menu = NSMenu::new(mtm);
        let entries: [(String, Sel); 2] = [
            (
                tr!("window-new-tab-page-edit-shortcut-menu"),
                sel!(editShortcut:),
            ),
            (tr!("window-new-tab-page-delete"), sel!(removeShortcut:)),
        ];
        for (title, action) in entries {
            let item = menu_item(mtm, &title, Some(action), "");
            item.set_target_action(self, action);
            item.setTag(isize::try_from(index).unwrap_or(-1));
            crate::cocoa::set_represented_object(&item, &NSString::from_str(url));
            menu.addItem(&item);
        }
        menu
    }

    /// The space and index of the shortcut a `tile_menu` item is for, if it is still there.
    fn menu_shortcut(&self, item: &objc2_app_kit::NSMenuItem) -> Option<(SpaceId, usize)> {
        let space = self.ivars().space.borrow().clone()?;
        let index = usize::try_from(item.tag()).ok()?;
        let url = item.representedObject()?.downcast::<NSString>().ok()?;
        shortcuts::list(&space)
            .get(index)
            .is_some_and(|s| s.url == url.to_string())
            .then_some((space, index))
    }

    pub(crate) fn layout(&self) {
        let ivars = self.ivars();
        let (Some(root), Some(search_box), Some(icon), Some(field), Some(grid)) = (
            ivars.root.get(),
            ivars.search_box.get(),
            ivars.search_icon.get(),
            ivars.field.get(),
            ivars.grid.get(),
        ) else {
            return;
        };
        if let Some(content) = ivars.content.get() {
            content.setFrame(root.bounds());
        }
        let bounds = root.bounds();
        let width = (bounds.size.width - 48.0).clamp(0.0, SEARCH_MAX_WIDTH);
        let x = ((bounds.size.width - width) / 2.0).round();
        let top = (bounds.size.height * CONTENT_TOP_RATIO).round();
        search_box.setFrame(NSRect::new(
            NSPoint::new(x, top),
            NSSize::new(width, SEARCH_HEIGHT),
        ));
        let icon_size = 18.0;
        icon.setFrame(NSRect::new(
            NSPoint::new(x + 16.0, top + (SEARCH_HEIGHT - icon_size) / 2.0),
            NSSize::new(icon_size, icon_size),
        ));
        let field_height = field.intrinsicContentSize().height.max(20.0);
        field.setFrame(NSRect::new(
            NSPoint::new(
                x + 16.0 + icon_size + 8.0,
                top + ((SEARCH_HEIGHT - field_height) / 2.0).round(),
            ),
            NSSize::new(
                (width - 16.0 - icon_size - 8.0 - 18.0).max(0.0),
                field_height,
            ),
        ));

        // Reduce columns when the tiles don't fit.
        let tiles = grid.subviews();
        let count = tiles.len();
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the column count derived from the width is a small positive number"
        )]
        let fit = ((bounds.size.width - 48.0 + TILE_GAP) / (TILE_WIDTH + TILE_GAP))
            .floor()
            .max(1.0) as usize;
        let columns = TILE_COLUMNS.min(fit).min(count.max(1));
        let rows = count.div_ceil(columns);
        #[expect(
            clippy::cast_precision_loss,
            reason = "column and row counts are small"
        )]
        let (grid_width, grid_height) = (
            columns as f64 * (TILE_WIDTH + TILE_GAP) - TILE_GAP,
            rows as f64 * (TILE_HEIGHT + TILE_GAP) - TILE_GAP,
        );
        grid.setFrame(NSRect::new(
            NSPoint::new(
                ((bounds.size.width - grid_width) / 2.0).round(),
                top + SEARCH_HEIGHT + SEARCH_TO_GRID,
            ),
            NSSize::new(grid_width.max(0.0), grid_height.max(0.0)),
        ));
        for (index, tile) in tiles.iter().enumerate() {
            #[expect(clippy::cast_precision_loss, reason = "positions are small")]
            let (column, row) = ((index % columns) as f64, (index / columns) as f64);
            tile.setFrame(NSRect::new(
                NSPoint::new(
                    column * (TILE_WIDTH + TILE_GAP),
                    row * (TILE_HEIGHT + TILE_GAP),
                ),
                NSSize::new(TILE_WIDTH, TILE_HEIGHT),
            ));
        }
    }

    /// Sheet for adding (`index` is `None`) or editing a shortcut.
    fn edit(&self, index: Option<usize>) {
        let Some(space) = self.ivars().space.borrow().clone() else {
            return;
        };
        let Some(controller) = controller_for_view(self.view()) else {
            return;
        };
        let mtm = self.mtm();
        let current = index.and_then(|i| shortcuts::list(&space).into_iter().nth(i));
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(&if current.is_some() {
            tr!("window-new-tab-page-edit-shortcut")
        } else {
            tr!("window-new-tab-page-add-shortcut")
        }));
        alert.addButtonWithTitle(&NSString::from_str(&tr!("window-new-tab-page-done")));
        crate::ui::add_cancel_button(&alert, &tr!("window-new-tab-page-cancel"));
        let accessory = flipped_view(mtm);
        accessory.setFrame(NSRect::new(
            NSPoint::new(0.0, 0.0),
            NSSize::new(280.0, 58.0),
        ));
        let name = NSTextField::new(mtm);
        name.setPlaceholderString(Some(&NSString::from_str(&tr!("window-new-tab-page-name"))));
        name.setFrame(NSRect::new(
            NSPoint::new(0.0, 0.0),
            NSSize::new(280.0, 24.0),
        ));
        let address = NSTextField::new(mtm);
        address.setPlaceholderString(Some(&NSString::from_str(&tr!("window-new-tab-page-url"))));
        address.setFrame(NSRect::new(
            NSPoint::new(0.0, 32.0),
            NSSize::new(280.0, 24.0),
        ));
        if let Some(current) = &current {
            name.setStringValue(&NSString::from_str(&current.title));
            address.setStringValue(&NSString::from_str(&current.url));
        }
        accessory.addSubview(&name);
        accessory.addSubview(&address);
        alert.setAccessoryView(Some(&accessory));
        alert
            .window()
            .setInitialFirstResponder(Some(if current.is_some() { &name } else { &address }));
        controller.present_alert_sheet(&alert, move |response| {
            if response != NSAlertFirstButtonReturn {
                return;
            }
            let Some(url) = noctis_core::resolve_location(
                &address.stringValue().to_string(),
                crate::window::search_engine(),
            )
            .filter(|u| matches!(u.scheme(), "http" | "https")) else {
                return;
            };
            let title = name.stringValue().to_string();
            let title = match title.trim() {
                "" => url
                    .host_str()
                    .unwrap_or(url.as_str())
                    .trim_start_matches("www.")
                    .to_owned(),
                title => title.to_owned(),
            };
            match (index, &current) {
                (Some(index), Some(current)) => {
                    // Skipped if the list changed so that `index` is another shortcut.
                    let unchanged = shortcuts::list(&space)
                        .get(index)
                        .is_some_and(|s| s.url == current.url && s.title == current.title);
                    if unchanged {
                        shortcuts::update(&space, index, &title, url.as_str());
                    }
                }
                (Some(_), None) => {}
                (None, _) => shortcuts::add(&space, &title, url.as_str()),
            }
        });
    }
}

fn flipped_view(mtm: MainThreadMarker) -> Retained<FlippedView> {
    // SAFETY: FlippedView subclasses NSView and is usable after `init`.
    unsafe { msg_send![FlippedView::alloc(mtm), init] }
}

/// Falls back to a globe symbol when the site has no icon.
fn shortcut_icon(shortcut: &Shortcut) -> Retained<NSImage> {
    let favicon = shortcut
        .icon
        .as_ref()
        .and_then(|data| NSImage::initWithData(NSImage::alloc(), data));
    composed_icon(favicon, "globe")
}

/// The favicon (or SF Symbol `symbol`) drawn inside a circle.
fn composed_icon(favicon: Option<Retained<NSImage>>, symbol: &str) -> Retained<NSImage> {
    let symbol = symbol_image(symbol, "").map(|image| {
        let configuration =
            objc2_app_kit::NSImageSymbolConfiguration::configurationWithPointSize_weight(
                18.0,
                // SAFETY: Reads an immutable AppKit-defined constant.
                unsafe { objc2_app_kit::NSFontWeightRegular },
            );
        image
            .imageWithSymbolConfiguration(&configuration)
            .unwrap_or(image)
    });
    let handler = RcBlock::new(move |rect: NSRect| -> Bool {
        // Resolved with the drawing appearance, so it follows light/dark.
        NSColor::labelColor()
            .colorWithAlphaComponent(TILE_ICON_FILL_ALPHA)
            .setFill();
        NSBezierPath::bezierPathWithOvalInRect(rect).fill();
        let inner = |size: NSSize| {
            NSRect::new(
                NSPoint::new(
                    rect.origin.x + (rect.size.width - size.width) / 2.0,
                    rect.origin.y + (rect.size.height - size.height) / 2.0,
                ),
                size,
            )
        };
        if let Some(favicon) = &favicon {
            favicon.drawInRect(inner(NSSize::new(TILE_FAVICON_SIZE, TILE_FAVICON_SIZE)));
        } else if let Some(symbol) = &symbol {
            // SF Symbols are template images; tint with the label color before drawing.
            let tinted = tinted(symbol, &NSColor::secondaryLabelColor());
            tinted.drawInRect(inner(symbol.size()));
        }
        Bool::YES
    });
    NSImage::imageWithSize_flipped_drawingHandler(
        NSSize::new(TILE_ICON_SIZE, TILE_ICON_SIZE),
        false,
        &handler,
    )
}

fn tinted(image: &NSImage, color: &NSColor) -> Retained<NSImage> {
    let image = image.retain_image();
    let color = color.retain_color();
    let size = image.size();
    let handler = RcBlock::new(move |rect: NSRect| -> Bool {
        image.drawInRect(rect);
        color.setFill();
        objc2_app_kit::NSRectFillUsingOperation(
            rect,
            objc2_app_kit::NSCompositingOperation::SourceAtop,
        );
        Bool::YES
    });
    NSImage::imageWithSize_flipped_drawingHandler(size, false, &handler)
}

trait RetainImage {
    fn retain_image(&self) -> Retained<NSImage>;
}
impl RetainImage for NSImage {
    fn retain_image(&self) -> Retained<NSImage> {
        objc2::Message::retain(self)
    }
}
trait RetainColor {
    fn retain_color(&self) -> Retained<NSColor>;
}
impl RetainColor for NSColor {
    fn retain_color(&self) -> Retained<NSColor> {
        objc2::Message::retain(self)
    }
}

define_class!(
    /// Shortcut button with a rounded hover background; ivars track whether the cursor is over it.
    #[unsafe(super(NSButton, NSControl, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisShortcutTile"]
    #[ivars = Cell<bool>]
    pub(crate) struct TileButton;

    impl TileButton {
        #[unsafe(method(updateTrackingAreas))]
        fn update_tracking_areas(&self) {
            for area in self.trackingAreas() {
                self.removeTrackingArea(&area);
            }
            let options = NSTrackingAreaOptions::MouseEnteredAndExited
                | NSTrackingAreaOptions::ActiveInActiveApp
                | NSTrackingAreaOptions::InVisibleRect;
            // SAFETY: The owner is self, which outlives the tracking area and removes it; no userInfo.
            let area = unsafe {
                NSTrackingArea::initWithRect_options_owner_userInfo(
                    NSTrackingArea::alloc(),
                    NSRect::ZERO,
                    options,
                    Some(self),
                    None,
                )
            };
            self.addTrackingArea(&area);
            // SAFETY: Calls NSView's implementation of the same method.
            let _: () = unsafe { msg_send![super(self), updateTrackingAreas] };
        }

        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, _event: &NSEvent) {
            self.ivars().set(true);
            NSView::setNeedsDisplay(self, true);
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            self.ivars().set(false);
            NSView::setNeedsDisplay(self, true);
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, rect: NSRect) {
            if self.ivars().get() || self.isHighlighted() {
                NSColor::labelColor()
                    .colorWithAlphaComponent(TILE_HOVER_ALPHA)
                    .setFill();
                NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(
                    self.bounds(),
                    TILE_CORNER_RADIUS,
                    TILE_CORNER_RADIUS,
                )
                .fill();
            }
            // SAFETY: Calls NSButton's implementation, which draws the icon and title.
            let _: () = unsafe { msg_send![super(self), drawRect: rect] };
        }
    }
);

impl TileButton {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Cell::new(false));
        // SAFETY: Calls NSButton's designated initializer (inherited from NSView).
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        // Keeps the visible rect, and with it the tracked area, inside the bounds.
        this.setClipsToBounds(true);
        this.setBordered(false);
        this.setImageScaling(NSImageScaling::ScaleNone);
        this.setContentTintColor(Some(&NSColor::labelColor()));
        this
    }
}

impl WindowController {
    /// Loads `url` in the tab showing the new tab page and focuses the page.
    pub(crate) fn open_from_new_tab_page(&self, url: &url::Url) {
        let shown = self.ivars().new_tab_page_tab.get();
        let web_view = shown
            .and_then(|id| {
                self.ivars()
                    .tabs
                    .borrow()
                    .iter()
                    .find(|t| t.id == id)
                    .map(|t| t.web_view.clone())
            })
            .or_else(|| self.active_web_view());
        if let Some(web_view) = web_view {
            crate::webkit::load(&web_view, url);
            if let Some(window) = self.ivars().window.get() {
                window.makeFirstResponder(Some(&web_view));
            }
        }
    }

    /// Overlays the new tab page if the active tab (or either Split View tab) has nothing loaded.
    pub(crate) fn refresh_new_tab_page(&self) {
        let ivars = self.ivars();
        let candidates = [self.active_tab(), self.split_partner()];
        let blank = {
            let tabs = ivars.tabs.borrow();
            candidates.into_iter().flatten().find_map(|id| {
                let tab = tabs.iter().find(|t| t.id == id)?;
                let empty = tab.pending.is_none()
                    && !tab.web_view.is_loading()
                    && tab
                        .web_view
                        .url()
                        .and_then(|u| u.absoluteString())
                        .is_none_or(|u| u.to_string() == "about:blank");
                empty.then(|| (id, tab.scope.space().cloned()))
            })
        };
        let previous = ivars
            .new_tab_page_tab
            .replace(blank.as_ref().map(|(id, _)| *id));
        let Some((id, space)) = blank else {
            if let Some(page) = ivars.new_tab_page.get() {
                page.view().setHidden(true);
            }
            return;
        };
        // Reposition when the Split View side showing the page changes.
        if previous != Some(id) && ivars.new_tab_page.get().is_some() {
            self.layout_content();
        }
        let page = self.new_tab_page();
        page.show_space(space.as_ref());
        page.view().setHidden(false);
    }

    pub(crate) fn new_tab_page_shown(&self) -> bool {
        self.ivars()
            .new_tab_page
            .get()
            .is_some_and(|page| !page.view().isHidden())
    }

    /// Creates the page on first use, above the page area.
    fn new_tab_page(&self) -> Retained<NewTabPage> {
        let ivars = self.ivars();
        if let Some(page) = ivars.new_tab_page.get() {
            return page.clone();
        }
        let page = NewTabPage::new(self.mtm());
        if let Some(window) = ivars.window.get() {
            crate::ui::set_new_tab_page_backdrop_active(
                page.view(),
                window.isKeyWindow() || window.isMainWindow(),
            );
        }
        if let (Some(root), Some(container)) = (
            ivars.window.get().and_then(|w| w.contentView()),
            ivars.container.get(),
        ) {
            root.addSubview_positioned_relativeTo(
                page.view(),
                objc2_app_kit::NSWindowOrderingMode::Above,
                Some(container),
            );
        }
        let _ = ivars.new_tab_page.set(page.clone());
        self.layout_content();
        page
    }

    /// Adjusts the backdrop tint to the window's active state; stays translucent while inactive.
    pub(crate) fn set_new_tab_page_active(&self, active: bool) {
        if let Some(page) = self.ivars().new_tab_page.get() {
            crate::ui::set_new_tab_page_backdrop_active(page.view(), active);
        }
    }

    /// `frame` is the page area below the toolbar; in Split View, only that tab's side.
    pub(crate) fn layout_new_tab_page(&self, frame: NSRect) {
        if let Some(page) = self.ivars().new_tab_page.get() {
            let pane = self
                .ivars()
                .new_tab_page_tab
                .get()
                .and_then(|id| self.split_frame(id, frame.size));
            let frame = pane.map_or(frame, |pane| {
                NSRect::new(
                    NSPoint::new(
                        frame.origin.x + pane.origin.x,
                        frame.origin.y + pane.origin.y,
                    ),
                    pane.size,
                )
            });
            page.view().setFrame(frame);
            page.layout();
        }
    }
}

/// Rebuilds the new tab page in every window after shortcuts change.
pub(crate) fn shortcuts_changed() {
    for controller in all_controllers() {
        controller.refresh_new_tab_page();
    }
}
