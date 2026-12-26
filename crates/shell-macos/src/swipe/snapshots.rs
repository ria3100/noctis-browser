// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Images kept for swipes to pages whose own image WebKit discarded.
//!
//! WebKit records an image of a page when leaving it and keeps it in memory the system may
//! purge; once purged, a swipe to that page shows only its background color. Right after the
//! current back/forward item changes, a copy of the previous item's image is taken, reduced and
//! compressed off the main thread, and kept in memory (never on disk). When a swipe shows no
//! image, the kept one goes into WebKit's snapshot layer before the first frame is drawn. With no
//! kept image either (such as right after launch), the layer would be white, or the background
//! color of the page; in the dark appearance it gets the color of the new tab page's backdrop.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::ptr::NonNull;

use block2::RcBlock;
use dispatch2::{DispatchQoS, DispatchQueue, GlobalQueueIdentifier};
use objc2::rc::{Retained, Weak};
use objc2::runtime::AnyObject;
use objc2::{msg_send, sel};
use objc2_app_kit::{NSAppearanceCustomization, NSUserInterfaceLayoutDirection};
use objc2_core_foundation::{
    CFBoolean, CFData, CFDictionary, CFMutableData, CFNumber, CFRetained, CFRunLoop,
    CFRunLoopActivity, CFRunLoopObserver, CFString, CFType, CGPoint, CGRect, CGSize,
    kCFRunLoopCommonModes,
};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGBitmapContextCreateImage, CGColorSpace, CGContext, CGImage,
    CGImageAlphaInfo, CGInterpolationQuality, kCGColorSpaceSRGB,
};
use objc2_foundation::{NSArray, NSObjectProtocol, NSRect, NSString};
use objc2_web_kit::{WKBackForwardListItem, WKWebView};

use super::{Event, find_layer, web_view_layer};

/// Limits of what is kept; the oldest images go first.
const MAX_IMAGES: usize = 120;
const MAX_BYTES: usize = 32 * 1024 * 1024;
/// Images are reduced to one pixel per point, and at most this many pixels wide.
const MAX_WIDTH: usize = 1600;
const JPEG_QUALITY: f64 = 0.6;
const JPEG_TYPE: &str = "public.jpeg";

const SNAPSHOT_LAYER_NAME: &str = "Gesture Swipe Snapshot Layer";
const ROOT_LAYER_NAME: &str = "Gesture Swipe Root Layer";
/// Placed above the swipe's root layer when the snapshot slides out from under the page (back,
/// left to right), below it when the snapshot slides in over the page.
const DIMMING_LAYER_NAME: &str = "Gesture Swipe Dimming Layer";
/// How deep below the web view's layer the swipe's layers are looked for.
const LAYER_DEPTH: usize = 4;
/// Before Core Animation commits the run loop's changes (order 2000000), so the first frame of the
/// swipe already has the image.
const FILL_OBSERVER_ORDER: isize = 1_000_000;

#[link(name = "ImageIO", kind = "framework")]
unsafe extern "C" {
    static kCGImageDestinationLossyCompressionQuality: &'static CFString;
    static kCGImageSourceShouldCacheImmediately: &'static CFString;
    fn CGImageDestinationCreateWithData(
        data: &CFMutableData,
        r#type: &CFString,
        count: usize,
        options: Option<&CFDictionary>,
    ) -> Option<NonNull<CFType>>;
    fn CGImageDestinationAddImage(
        destination: &CFType,
        image: &CGImage,
        properties: Option<&CFDictionary>,
    );
    fn CGImageDestinationFinalize(destination: &CFType) -> bool;
    fn CGImageSourceCreateWithData(
        data: &CFData,
        options: Option<&CFDictionary>,
    ) -> Option<NonNull<CFType>>;
    fn CGImageSourceCreateImageAtIndex(
        source: &CFType,
        index: usize,
        options: Option<&CFDictionary>,
    ) -> Option<NonNull<CGImage>>;
}

/// Compressed images, oldest first, each kept for a key (a back/forward item) of an owner (a web
/// view).
struct Store<K> {
    entries: VecDeque<Entry<K>>,
    bytes: usize,
    max_images: usize,
    max_bytes: usize,
}

struct Entry<K> {
    key: K,
    owner: u64,
    image: Vec<u8>,
}

impl<K> Store<K> {
    const fn new(max_images: usize, max_bytes: usize) -> Self {
        Self {
            entries: VecDeque::new(),
            bytes: 0,
            max_images,
            max_bytes,
        }
    }

    /// Keeps `image` for `key` in place of the one kept for keys matching `same`, dropping the
    /// oldest images over the limits.
    fn insert(&mut self, key: K, owner: u64, image: Vec<u8>, same: impl Fn(&K) -> bool) {
        self.retain(|k, _| !same(k));
        if image.len() > self.max_bytes {
            return;
        }
        self.bytes += image.len();
        self.entries.push_back(Entry { key, owner, image });
        while self.entries.len() > self.max_images || self.bytes > self.max_bytes {
            if let Some(oldest) = self.entries.pop_front() {
                self.bytes -= oldest.image.len();
            }
        }
    }

    /// The image of the first key matching `matches`, which then counts as the newest.
    fn get(&mut self, matches: impl Fn(&K) -> bool) -> Option<&[u8]> {
        let index = self.entries.iter().position(|e| matches(&e.key))?;
        let entry = self.entries.remove(index)?;
        self.entries.push_back(entry);
        self.entries.back().map(|e| e.image.as_slice())
    }

    fn retain(&mut self, keep: impl Fn(&K, u64) -> bool) {
        self.entries.retain(|e| keep(&e.key, e.owner));
        self.bytes = self.entries.iter().map(|e| e.image.len()).sum();
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.bytes = 0;
    }
}

/// A web view whose items' images are kept.
struct Page {
    web_view: Weak<WKWebView>,
    owner: u64,
    current: Option<Weak<WKBackForwardListItem>>,
}

/// An image being reduced and compressed.
struct Pending {
    token: u64,
    owner: u64,
    item: Weak<WKBackForwardListItem>,
}

struct State {
    pages: Vec<Page>,
    pending: Vec<Pending>,
    store: Store<Weak<WKBackForwardListItem>>,
    next_id: u64,
}

impl State {
    fn next_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    fn page(&mut self, web_view: &WKWebView) -> &mut Page {
        self.pages.retain(|p| p.web_view.load().is_some());
        let index = self
            .pages
            .iter()
            .position(|p| is_same(p.web_view.load().as_deref(), web_view));
        let index = index.unwrap_or_else(|| {
            let owner = self.next_id();
            self.pages.push(Page {
                web_view: Weak::new(web_view),
                owner,
                current: None,
            });
            self.pages.len() - 1
        });
        &mut self.pages[index]
    }

    fn owner(&self, web_view: &WKWebView) -> Option<u64> {
        self.pages
            .iter()
            .find(|p| is_same(p.web_view.load().as_deref(), web_view))
            .map(|p| p.owner)
    }
}

thread_local! {
    static STATE: RefCell<State> = const {
        RefCell::new(State {
            pages: Vec::new(),
            pending: Vec::new(),
            store: Store::new(MAX_IMAGES, MAX_BYTES),
            next_id: 0,
        })
    };
}

pub(super) fn notify(web_view: &WKWebView, event: &Event) {
    match event {
        Event::Committed | Event::UrlChanged => keep_previous(web_view),
        Event::GestureBegan => fill_before_drawing(web_view),
        Event::Closed => forget(web_view),
        _ => {}
    }
}

pub(super) fn forget_all() {
    STATE.with_borrow_mut(|state| {
        state.store.clear();
        state.pending.clear();
    });
}

/// Also runs from drops while the thread's locals are destroyed at exit, when there is nothing
/// left to forget.
fn forget(web_view: &WKWebView) {
    let _ = STATE.try_with(|state| {
        let state = &mut *state.borrow_mut();
        let Some(owner) = state.owner(web_view) else {
            return;
        };
        state.pages.retain(|p| p.owner != owner);
        state.pending.retain(|p| p.owner != owner);
        state.store.retain(|_, o| o != owner);
    });
}

fn is_same<T>(a: Option<&T>, b: &T) -> bool {
    a.is_some_and(|a| std::ptr::eq(a, b))
}

/// When the current item changed, keeps the image WebKit recorded of the previous one.
fn keep_previous(web_view: &WKWebView) {
    // SAFETY: Reads the web view's back/forward list and its current item.
    let current = unsafe { web_view.backForwardList().currentItem() };
    let (owner, previous) = STATE.with_borrow_mut(|state| {
        let page = state.page(web_view);
        let previous = page.current.take().and_then(|item| item.load());
        page.current = current.as_deref().map(Weak::new);
        (page.owner, previous)
    });
    if let Some(previous) = previous
        && !is_same(current.as_deref(), &previous)
    {
        keep(web_view, owner, &previous);
    }
}

fn keep(web_view: &WKWebView, owner: u64, item: &WKBackForwardListItem) {
    if !item.respondsToSelector(sel!(_copySnapshotForTesting)) {
        return;
    }
    // SAFETY: Private WKBackForwardListItem method (checked with respondsToSelector) returning a
    // CGImage the caller owns, or NULL when the item has no image.
    let image: *mut CGImage = unsafe { msg_send![item, _copySnapshotForTesting] };
    let Some(image) = NonNull::new(image) else {
        return;
    };
    // SAFETY: The image was returned at +1 and is released by `CFRetained`.
    let image = unsafe { CFRetained::from_raw(image) };
    let scale = web_view.window().map_or(1.0, |w| w.backingScaleFactor());
    let token = STATE.with_borrow_mut(|state| {
        let token = state.next_id();
        state.pending.push(Pending {
            token,
            owner,
            item: Weak::new(item),
        });
        token
    });
    DispatchQueue::global_queue(GlobalQueueIdentifier::QualityOfService(
        DispatchQoS::Utility,
    ))
    .exec_async(move || {
        let compressed = compress(&image, scale);
        DispatchQueue::main().exec_async(move || kept(token, compressed));
    });
}

/// On the main queue, with the result of `compress`.
fn kept(token: u64, compressed: Option<Vec<u8>>) {
    STATE.with_borrow_mut(|state| {
        let Some(index) = state.pending.iter().position(|p| p.token == token) else {
            return;
        };
        let pending = state.pending.swap_remove(index);
        state.store.retain(|item, _| item.load().is_some());
        let (Some(image), Some(item)) = (compressed, pending.item.load()) else {
            return;
        };
        if !state.pages.iter().any(|p| p.owner == pending.owner) {
            return;
        }
        state
            .store
            .insert(pending.item, pending.owner, image, |kept| {
                is_same(kept.load().as_deref(), &*item)
            });
    });
}

/// Fills WebKit's snapshot layer, created right after the gesture begins, before it is drawn.
fn fill_before_drawing(web_view: &WKWebView) {
    let has_images = STATE.with_borrow(|state| {
        state
            .owner(web_view)
            .is_some_and(|owner| state.store.entries.iter().any(|e| e.owner == owner))
    });
    if !has_images && !is_dark(web_view) {
        return;
    }
    let web_view = Weak::new(web_view);
    let block = RcBlock::new(move |_: *mut CFRunLoopObserver, _: CFRunLoopActivity| {
        if let Some(web_view) = web_view.load() {
            fill(&web_view);
        }
    });
    let activities = CFRunLoopActivity::BeforeWaiting | CFRunLoopActivity::Exit;
    // SAFETY: The default allocator and a block taking the observer and activity; the observer
    // does not repeat, so the run loop invalidates it after it runs once.
    let observer = unsafe {
        CFRunLoopObserver::with_handler(
            None,
            activities.0,
            false,
            FILL_OBSERVER_ORDER,
            Some(&block),
        )
    };
    if let (Some(observer), Some(run_loop)) = (observer, CFRunLoop::main()) {
        // SAFETY: kCFRunLoopCommonModes is a constant CFString; common modes include event
        // tracking, in which the swipe runs.
        run_loop.add_observer(Some(&observer), unsafe { kCFRunLoopCommonModes });
    }
}

fn fill(web_view: &WKWebView) {
    let Some(root) = web_view_layer(web_view) else {
        return;
    };
    let Some(layer) = find_layer(&root, SNAPSHOT_LAYER_NAME, LAYER_DEPTH) else {
        return;
    };
    // SAFETY: CALayer's `contents` returns an object or nil.
    let contents: Option<Retained<AnyObject>> = unsafe { msg_send![&*layer, contents] };
    if contents.is_some() {
        return;
    }
    if !fill_with_kept_image(web_view, &root, &layer) && is_dark(web_view) {
        fill_with_backdrop(web_view, &root);
    }
}

fn is_dark(web_view: &WKWebView) -> bool {
    crate::ui::is_dark(&web_view.effectiveAppearance())
}

/// Colors the layer behind WebKit's snapshot layer.
fn fill_with_backdrop(web_view: &WKWebView, root: &AnyObject) {
    let Some(layer) = find_layer(root, ROOT_LAYER_NAME, LAYER_DEPTH) else {
        return;
    };
    let color = RcBlock::new(move || {
        let color = crate::ui::tokens::color::window().CGColor();
        // SAFETY: CALayer's `backgroundColor` takes a CGColor; the layer's delegate disables
        // implicit animations.
        let _: () = unsafe { msg_send![&*layer, setBackgroundColor: &*color] };
    });
    web_view
        .effectiveAppearance()
        .performAsCurrentDrawingAppearance(&color);
}

/// Whether there was a kept image.
fn fill_with_kept_image(web_view: &WKWebView, root: &AnyObject, layer: &AnyObject) -> bool {
    let Some(item) = swipe_direction(web_view, root).and_then(|f| target_item(web_view, f)) else {
        return false;
    };
    let image = STATE.with_borrow_mut(|state| {
        state
            .store
            .get(|kept| is_same(kept.load().as_deref(), &*item))
            .and_then(decompress)
    });
    let Some(image) = image else {
        return false;
    };
    // SAFETY: CALayer's `bounds` is a CGRect.
    let bounds: NSRect = unsafe { msg_send![layer, bounds] };
    if bounds.size.width <= 0.0 {
        return false;
    }
    // WebKit's gravity keeps the top left corner; the scale fits the image to the width.
    let scale = to_f64(CGImage::width(Some(&image))) / bounds.size.width;
    let image: &CGImage = &image;
    // SAFETY: A CGImage is a CFType, which is toll-free bridged to an Objective-C object.
    let contents: &AnyObject = unsafe { &*std::ptr::from_ref(image).cast::<AnyObject>() };
    // SAFETY: CALayer's `contentsScale` is a CGFloat and `contents` takes a CGImage; the layer's
    // delegate disables implicit animations.
    unsafe {
        let _: () = msg_send![layer, setContentsScale: scale];
        let _: () = msg_send![layer, setContents: contents];
    }
    true
}

/// Whether the swipe goes forward (`Some(true)`) or back, from the order WebKit gave its layers.
fn swipe_direction(web_view: &WKWebView, root: &AnyObject) -> Option<bool> {
    let left_to_right =
        web_view.userInterfaceLayoutDirection() == NSUserInterfaceLayoutDirection::LeftToRight;
    let order = find_layer(root, ROOT_LAYER_NAME, LAYER_DEPTH).and_then(|swipe_root| {
        // SAFETY: CALayer's `superlayer` returns a CALayer or nil.
        let parent: Option<Retained<AnyObject>> = unsafe { msg_send![&*swipe_root, superlayer] };
        // SAFETY: CALayer's `sublayers` returns an NSArray of CALayers or nil.
        let siblings: Option<Retained<NSArray<AnyObject>>> =
            unsafe { msg_send![&*parent?, sublayers] };
        let siblings = siblings?;
        let root_index = siblings
            .iter()
            .position(|l| Retained::as_ptr(&l) == Retained::as_ptr(&swipe_root))?;
        let dimming_index = siblings.iter().position(|l| {
            // SAFETY: CALayer's `name` returns an NSString or nil.
            let name: Option<Retained<NSString>> = unsafe { msg_send![&*l, name] };
            name.is_some_and(|n| n.to_string() == DIMMING_LAYER_NAME)
        })?;
        Some(dimming_index > root_index)
    });
    match order {
        Some(snapshot_below) => Some(left_to_right != snapshot_below),
        // SAFETY: Reads whether the web view can go back or forward.
        None => match unsafe { (web_view.canGoBack(), web_view.canGoForward()) } {
            (true, false) => Some(false),
            (false, true) => Some(true),
            _ => None,
        },
    }
}

/// The item a swipe goes to: the nearest one in that direction that was not added by a script
/// without user interaction, as WebKit chooses.
fn target_item(web_view: &WKWebView, forward: bool) -> Option<Retained<WKBackForwardListItem>> {
    // SAFETY: Reads the web view's back/forward list.
    let list = unsafe { web_view.backForwardList() };
    // SAFETY: Reads the list's items; the back list is oldest first, the forward list nearest
    // first.
    let items = unsafe {
        if forward {
            list.forwardList()
        } else {
            list.backList()
        }
    };
    let skipped = |item: &WKBackForwardListItem| {
        item.respondsToSelector(sel!(_wasCreatedByJSWithoutUserInteraction))
            // SAFETY: Private BOOL getter, checked with respondsToSelector.
            && unsafe { msg_send![item, _wasCreatedByJSWithoutUserInteraction] }
    };
    if forward {
        items.iter().find(|item| !skipped(item))
    } else {
        items.to_vec().into_iter().rev().find(|item| !skipped(item))
    }
}

/// `image` reduced to one pixel per point (`scale` pixels per point) and compressed.
fn compress(image: &CGImage, scale: f64) -> Option<Vec<u8>> {
    let (width, height) = (CGImage::width(Some(image)), CGImage::height(Some(image)));
    if width == 0 || height == 0 {
        return None;
    }
    let (target_width, target_height) = reduced_size(width, height, scale);
    // SAFETY: kCGColorSpaceSRGB is a constant CFString.
    let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))?;
    // SAFETY: A null data pointer lets the context allocate its own memory.
    let context = unsafe {
        CGBitmapContextCreate(
            std::ptr::null_mut(),
            target_width,
            target_height,
            8,
            0,
            Some(&space),
            CGImageAlphaInfo::NoneSkipLast.0,
        )
    }?;
    CGContext::set_interpolation_quality(Some(&context), CGInterpolationQuality::Medium);
    let rect = CGRect::new(
        CGPoint::ZERO,
        CGSize::new(to_f64(target_width), to_f64(target_height)),
    );
    CGContext::draw_image(Some(&context), rect, Some(image));
    let reduced = CGBitmapContextCreateImage(Some(&context))?;

    let data = CFMutableData::new(None, 0)?;
    // SAFETY: Creates a destination writing one JPEG image into `data`.
    let destination = unsafe {
        CGImageDestinationCreateWithData(&data, &CFString::from_static_str(JPEG_TYPE), 1, None)
    }?;
    // SAFETY: Returned at +1.
    let destination = unsafe { CFRetained::from_raw(destination) };
    let quality = CFNumber::new_f64(JPEG_QUALITY);
    // SAFETY: The ImageIO key is a constant CFString.
    let options = CFDictionary::<CFString, CFType>::from_slices(
        &[unsafe { kCGImageDestinationLossyCompressionQuality }],
        &[&quality],
    );
    // SAFETY: `destination` takes one image, added once before finalizing.
    let finished = unsafe {
        CGImageDestinationAddImage(&destination, &reduced, Some(options.as_opaque()));
        CGImageDestinationFinalize(&destination)
    };
    finished.then(|| data.to_vec())
}

/// Decodes an image kept by `compress`.
fn decompress(compressed: &[u8]) -> Option<CFRetained<CGImage>> {
    let data = CFData::from_bytes(compressed);
    // SAFETY: Creates an image source reading `data`.
    let source = unsafe { CGImageSourceCreateWithData(&data, None) }?;
    // SAFETY: Returned at +1.
    let source = unsafe { CFRetained::from_raw(source) };
    // SAFETY: The ImageIO key is a constant CFString.
    let options = CFDictionary::<CFString, CFType>::from_slices(
        &[unsafe { kCGImageSourceShouldCacheImmediately }],
        &[CFBoolean::new(true)],
    );
    // SAFETY: Decodes the source's first image now.
    let image = unsafe { CGImageSourceCreateImageAtIndex(&source, 0, Some(options.as_opaque())) }?;
    // SAFETY: Returned at +1.
    Some(unsafe { CFRetained::from_raw(image) })
}

/// The size of a `width` × `height` image at one pixel per point, at most `MAX_WIDTH` wide.
fn reduced_size(width: usize, height: usize, scale: f64) -> (usize, usize) {
    let factor = (1.0 / scale.max(1.0)).min(to_f64(MAX_WIDTH) / to_f64(width));
    (scaled(width, factor), scaled(height, factor))
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "image sizes are small positive numbers"
)]
fn scaled(length: usize, factor: f64) -> usize {
    ((to_f64(length) * factor).round() as usize).max(1)
}

#[expect(clippy::cast_precision_loss, reason = "image sizes are far below 2^52")]
fn to_f64(length: usize) -> f64 {
    length as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> Store<u32> {
        Store::new(3, 10)
    }

    #[test]
    fn keeps_one_image_per_key() {
        let mut store = store();
        store.insert(1, 7, vec![0; 2], |k| *k == 1);
        store.insert(1, 7, vec![0; 3], |k| *k == 1);
        assert_eq!(store.entries.len(), 1);
        assert_eq!(store.bytes, 3);
        assert_eq!(store.get(|k| *k == 1).map(<[u8]>::len), Some(3));
    }

    #[test]
    fn drops_the_oldest_over_the_limits() {
        let mut store = store();
        for key in 1..=4 {
            store.insert(key, 7, vec![0; 1], |k| *k == key);
        }
        assert!(store.get(|k| *k == 1).is_none());
        assert_eq!(store.entries.len(), 3);

        store.insert(5, 7, vec![0; 9], |k| *k == 5);
        assert_eq!(
            store.entries.iter().map(|e| e.key).collect::<Vec<_>>(),
            [4, 5]
        );
        assert_eq!(store.bytes, 10);

        store.insert(6, 7, vec![0; 11], |k| *k == 6);
        assert!(
            store.get(|k| *k == 6).is_none(),
            "larger than the whole store"
        );
    }

    #[test]
    fn an_image_used_counts_as_the_newest() {
        let mut store = store();
        for key in 1..=3 {
            store.insert(key, 7, vec![0; 1], |k| *k == key);
        }
        assert!(store.get(|k| *k == 1).is_some());
        store.insert(4, 7, vec![0; 1], |k| *k == 4);
        assert!(store.get(|k| *k == 1).is_some());
        assert!(store.get(|k| *k == 2).is_none());
    }

    #[test]
    fn forgets_an_owner_or_everything() {
        let mut store = store();
        store.insert(1, 7, vec![0; 2], |k| *k == 1);
        store.insert(2, 8, vec![0; 3], |k| *k == 2);
        store.retain(|_, owner| owner != 7);
        assert_eq!(store.entries.iter().map(|e| e.key).collect::<Vec<_>>(), [2]);
        assert_eq!(store.bytes, 3);
        store.clear();
        assert!(store.entries.is_empty());
        assert_eq!(store.bytes, 0);
    }

    #[test]
    fn reduces_to_one_pixel_per_point_within_the_width() {
        assert_eq!(reduced_size(2800, 1800, 2.0), (1400, 900));
        assert_eq!(reduced_size(4000, 2000, 2.0), (1600, 800));
        assert_eq!(reduced_size(1000, 500, 1.0), (1000, 500));
        assert_eq!(reduced_size(3, 1, 2.0), (2, 1));
    }
}
