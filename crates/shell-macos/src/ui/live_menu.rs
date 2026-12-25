// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A context menu whose items are made each time it opens, from the state at that moment.

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSMenu, NSMenuDelegate};
use objc2_foundation::{NSObject, NSObjectProtocol};

type Build = Box<dyn Fn() -> Option<Retained<NSMenu>>>;

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisLiveMenuDelegate"]
    #[ivars = Build]
    struct LiveMenuDelegate;

    unsafe impl NSObjectProtocol for LiveMenuDelegate {}

    unsafe impl NSMenuDelegate for LiveMenuDelegate {
        #[unsafe(method(menuNeedsUpdate:))]
        fn menu_needs_update(&self, menu: &NSMenu) {
            fill(menu, (self.ivars())());
        }
    }
);

/// The menu to give a view, and the delegate that refills it, which the menu holds weakly.
pub(crate) struct LiveMenu {
    pub(crate) menu: Retained<NSMenu>,
    _delegate: Retained<LiveMenuDelegate>,
}

impl LiveMenu {
    /// `build` makes the items; it runs now, so the menu is never empty, and each time the menu
    /// opens.
    pub(crate) fn new(
        mtm: MainThreadMarker,
        build: impl Fn() -> Option<Retained<NSMenu>> + 'static,
    ) -> Self {
        let build: Build = Box::new(build);
        let first = build();
        let delegate = LiveMenuDelegate::alloc(mtm).set_ivars(build);
        // SAFETY: NSObject's init on a freshly allocated object with ivars set.
        let delegate: Retained<LiveMenuDelegate> = unsafe { msg_send![super(delegate), init] };
        let menu = NSMenu::new(mtm);
        fill(&menu, first);
        menu.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        Self {
            menu,
            _delegate: delegate,
        }
    }
}

/// Replaces `menu`'s items with those of `fresh`.
fn fill(menu: &NSMenu, fresh: Option<Retained<NSMenu>>) {
    menu.removeAllItems();
    let Some(fresh) = fresh else {
        return;
    };
    for item in fresh.itemArray() {
        fresh.removeItem(&item);
        menu.addItem(&item);
    }
}
