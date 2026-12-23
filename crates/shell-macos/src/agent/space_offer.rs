// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The prompt for an external program's first connection that also chooses its space: the
//! profile's first space, or a space for agents.

use std::cell::{OnceCell, RefCell};

use noctis_core::agent_space::{AGENTS_SPACE_NAME, Choice, Options, options};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSApplication, NSButton,
    NSControlStateValueOff, NSControlStateValueOn, NSFont, NSPopUpButton, NSStackView,
    NSStackViewGravity, NSTextField, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{NSEdgeInsets, NSObject, NSObjectProtocol, NSSize, NSString};

use crate::space::{self, ProfileId};
use crate::ui::tokens::spacing;

/// Width of the choices under the message.
const ACCESSORY_WIDTH: f64 = 300.0;
/// Indent of the note under the second choice, to line up with its title.
const NOTE_INDENT: f64 = 22.0;
const ROW_SPACING: f64 = spacing::STANDARD;

/// The profile and the option, as shown, allowed for the program.
pub(super) struct Answer {
    pub(super) profile: ProfileId,
    pub(super) choice: Choice,
}

#[derive(Default)]
struct Ivars {
    profiles: OnceCell<Vec<ProfileId>>,
    popup: OnceCell<Retained<NSPopUpButton>>,
    first: OnceCell<Retained<NSButton>>,
    agents: OnceCell<Retained<NSButton>>,
    /// The options as last shown.
    shown: RefCell<Option<Options>>,
}

define_class!(
    /// Updates the choices when another profile is picked.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisAgentSpaceChooser"]
    #[ivars = Ivars]
    struct Chooser;

    unsafe impl NSObjectProtocol for Chooser {}

    impl Chooser {
        #[unsafe(method(profileChanged:))]
        fn profile_changed(&self, _sender: &AnyObject) {
            self.refresh();
        }

        /// The radio buttons share this action, which groups them.
        #[unsafe(method(choiceChanged:))]
        fn choice_changed(&self, _sender: &AnyObject) {}
    }
);

impl Chooser {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars::default());
        // SAFETY: Initializes a freshly allocated object with ivars set using NSObject's init.
        unsafe { msg_send![super(this), init] }
    }

    fn profile(&self) -> Option<ProfileId> {
        let profiles = self.ivars().profiles.get()?;
        let index = self.ivars().popup.get().map_or(0, |popup| {
            usize::try_from(popup.indexOfSelectedItem()).unwrap_or(0)
        });
        profiles.get(index).cloned()
    }

    /// Names the options after the chosen profile's spaces.
    fn refresh(&self) {
        let (Some(first), Some(agents)) = (self.ivars().first.get(), self.ivars().agents.get())
        else {
            return;
        };
        let shown = self
            .profile()
            .and_then(|profile| space::read_registry(|r| options(r, &profile)));
        let Some(shown) = shown else {
            self.ivars().shown.replace(None);
            return;
        };
        first.setTitle(&NSString::from_str(&tr!(
            "agent-client-use-space",
            space = shown.first.name.as_str()
        )));
        let agents_title = shown.agents.as_ref().map_or_else(
            || tr!("agent-client-create-space", space = AGENTS_SPACE_NAME),
            |existing| tr!("agent-client-use-space", space = existing.name.as_str()),
        );
        agents.setTitle(&NSString::from_str(&agents_title));
        // A profile whose first space is the one for agents offers it once.
        let same = shown
            .agents
            .as_ref()
            .is_some_and(|a| a.id == shown.first.id);
        first.setEnabled(!same);
        if same {
            first.setState(NSControlStateValueOff);
            agents.setState(NSControlStateValueOn);
        }
        self.ivars().shown.replace(Some(shown));
    }

    fn choice(&self) -> Option<Choice> {
        let agents = self
            .ivars()
            .agents
            .get()
            .is_some_and(|agents| agents.state() == NSControlStateValueOn);
        Some(self.ivars().shown.borrow().as_ref()?.choice(agents))
    }
}

/// Asks whether the program may connect, and to which space; `None` when it is not allowed.
pub(super) fn ask(name: &str, path: &str, initial: &ProfileId) -> Option<Answer> {
    let mtm = MainThreadMarker::new()?;
    let chooser = Chooser::new(mtm);
    let profiles = space::all_profiles();
    let ids: Vec<ProfileId> = profiles.iter().map(|p| p.id.clone()).collect();
    let initial_index = ids.iter().position(|id| id == initial).unwrap_or(0);
    let _ = chooser.ivars().profiles.set(ids);

    let stack = NSStackView::new(mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    stack.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
    stack.setSpacing(ROW_SPACING);
    if profiles.len() > 1 {
        let popup = NSPopUpButton::new(mtm);
        for profile in &profiles {
            popup.addItemWithTitle(&NSString::from_str(&profile.name));
        }
        popup.selectItemAtIndex(isize::try_from(initial_index).unwrap_or(0));
        crate::cocoa::TargetAction::set_target_action(&***popup, &chooser, sel!(profileChanged:));
        let label =
            NSTextField::labelWithString(&NSString::from_str(&tr!("spaces-profile-label")), mtm);
        let row = NSStackView::stackViewWithViews(
            &objc2_foundation::NSArray::from_slice(&[&*label as &NSView, &*popup as &NSView]),
            mtm,
        );
        row.setSpacing(ROW_SPACING);
        stack.addView_inGravity(&row, NSStackViewGravity::Top);
        let _ = chooser.ivars().popup.set(popup);
    }
    let radio = |title: &str| {
        // SAFETY: The target is the chooser, which outlives the alert's modal session.
        unsafe {
            NSButton::radioButtonWithTitle_target_action(
                &NSString::from_str(title),
                Some(&**chooser),
                Some(sel!(choiceChanged:)),
                mtm,
            )
        }
    };
    let first = radio("");
    let agents = radio("");
    first.setState(NSControlStateValueOn);
    let note = NSTextField::wrappingLabelWithString(
        &NSString::from_str(&tr!("agent-client-create-space-note")),
        mtm,
    );
    note.setFont(Some(&NSFont::systemFontOfSize(
        NSFont::smallSystemFontSize(),
    )));
    note.setTextColor(Some(&objc2_app_kit::NSColor::secondaryLabelColor()));
    note.setPreferredMaxLayoutWidth(ACCESSORY_WIDTH - NOTE_INDENT);
    let note_row = NSStackView::stackViewWithViews(
        &objc2_foundation::NSArray::from_slice(&[&*note as &NSView]),
        mtm,
    );
    note_row.setEdgeInsets(NSEdgeInsets {
        top: 0.0,
        left: NOTE_INDENT,
        bottom: 0.0,
        right: 0.0,
    });
    for view in [&*first as &NSView, &*agents, &*note_row] {
        stack.addView_inGravity(view, NSStackViewGravity::Top);
    }
    stack.setCustomSpacing_afterView(2.0, &agents);
    let first_radio = first.clone();
    let _ = chooser.ivars().first.set(first);
    let _ = chooser.ivars().agents.set(agents);
    chooser.refresh();
    let height = stack.fittingSize().height;
    stack.setFrameSize(NSSize::new(ACCESSORY_WIDTH, height));

    let alert = NSAlert::new(mtm);
    alert.setAlertStyle(NSAlertStyle::Warning);
    alert.setMessageText(&NSString::from_str(&tr!(
        "agent-client-connect-title",
        name = name
    )));
    alert.setInformativeText(&NSString::from_str(&tr!(
        "agent-client-connect-choose-message",
        path = path
    )));
    alert.setAccessoryView(Some(&stack));
    let allow = alert.addButtonWithTitle(&NSString::from_str(&tr!("agent-client-allow")));
    let deny = alert.addButtonWithTitle(&NSString::from_str(&tr!("agent-client-deny")));
    let focus: &NSView = match chooser.ivars().popup.get() {
        Some(popup) => popup,
        None => &first_radio,
    };
    let _keys = crate::ui::no_default_button(&alert, &allow, &deny, focus);
    NSApplication::sharedApplication(mtm).activate();
    if alert.runModal() != NSAlertFirstButtonReturn {
        return None;
    }
    Some(Answer {
        profile: chooser.profile()?,
        choice: chooser.choice()?,
    })
}

/// Asks whether to make `profile`'s space for agents and let the program connect to it.
pub(super) fn ask_create(name: &str, path: &str, profile: &str) -> bool {
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    let alert = NSAlert::new(mtm);
    alert.setAlertStyle(NSAlertStyle::Warning);
    alert.setMessageText(&NSString::from_str(&tr!(
        "agent-client-connect-title",
        name = name
    )));
    alert.setInformativeText(&NSString::from_str(&tr!(
        "agent-client-create-connect-message",
        path = path,
        profile = profile,
        space = AGENTS_SPACE_NAME
    )));
    let allow = alert.addButtonWithTitle(&NSString::from_str(&tr!("agent-client-create-allow")));
    let deny = alert.addButtonWithTitle(&NSString::from_str(&tr!("agent-client-deny")));
    let _keys = crate::ui::no_default_button(&alert, &allow, &deny, &deny);
    NSApplication::sharedApplication(mtm).activate();
    alert.runModal() == NSAlertFirstButtonReturn
}

/// Tells the user the program was not connected because its space could not be made or saved.
pub(super) fn show_failure(name: &str) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let alert = NSAlert::new(mtm);
    alert.setAlertStyle(NSAlertStyle::Warning);
    alert.setMessageText(&NSString::from_str(&tr!(
        "agent-client-space-failed-title",
        name = name
    )));
    alert.setInformativeText(&NSString::from_str(&tr!(
        "agent-client-space-failed-message"
    )));
    alert.runModal();
}
