// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The confirmation bar drawn in Swift (`NOCTIS_SWIFT_UI=1`). The wait, whether allowing is
//! offered and what a press does are decided in Rust, which measures the text and titles to size
//! the bar.

use objc2::rc::Weak;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, Message};
use objc2_app_kit::{
    NSFont, NSFontAttributeName, NSStringDrawing, NSStringDrawingOptions,
    NSStringNSExtendedStringDrawing,
};
use objc2_foundation::{NSDictionary, NSSize, NSString};

use super::layout::{BUTTON_PADDING, MAX_LINES, Measure, STACKED_MAX_LINES, SYMBOL, Second};
use crate::ui::tokens::text;

use crate::swift_ui::SwiftView;
use crate::swift_ui::contract::{Action, ApprovalAction, ApprovalBarSnapshot, ApprovalChoice};
use crate::window::WindowController;

/// What the Swift bar said about the text of one confirmation.
#[derive(Clone, Copy)]
pub(super) struct Report {
    shown: u64,
    width: f64,
    height: f64,
    fits: bool,
}

/// What the bar knows when a button is pressed.
struct State {
    shown: u64,
    armed: bool,
    cut_off: bool,
    report: Option<Report>,
    width: f64,
    height: f64,
}

impl State {
    /// Allowing also needs Swift to have said, for this confirmation and this size, that the whole
    /// text is on screen.
    fn whole_text_shown(&self) -> bool {
        !self.cut_off
            && self.report.is_some_and(|report| {
                report.fits
                    && report.shown == self.shown
                    && (report.width - self.width).abs() < 0.5
                    && (report.height - self.height).abs() < 0.5
            })
    }

    /// Whether a press of `choice`, drawn for confirmation `shown`, is taken.
    fn takes(&self, shown: u64, choice: &ApprovalChoice) -> bool {
        shown == self.shown
            && self.armed
            && match choice {
                ApprovalChoice::Deny | ApprovalChoice::Read => true,
                ApprovalChoice::Allow => self.whole_text_shown(),
            }
    }
}

/// Space a label leaves at each side of its text.
const LABEL_PADDING: f64 = 2.0;

/// The bar's sizes, from its strings and fonts.
pub(super) struct Metrics;

fn attributes(font: &NSFont) -> objc2::rc::Retained<NSDictionary<NSString, AnyObject>> {
    // SAFETY: Reads AppKit's attribute name constant.
    let key = unsafe { NSFontAttributeName };
    let value: &AnyObject = font;
    NSDictionary::from_slices(&[key], &[value])
}

/// Width of a text button titled `title`.
fn button_width(title: &str) -> f64 {
    let font = NSFont::systemFontOfSize(text::body());
    // SAFETY: The attributes are a font under its own key.
    let size = unsafe { NSString::from_str(title).sizeWithAttributes(Some(&attributes(&font))) };
    size.width.ceil() + BUTTON_PADDING * 2.0
}

impl Measure for Metrics {
    fn icon_width(&self) -> f64 {
        crate::ui::symbol_image(SYMBOL, "").map_or(0.0, |image| image.size().width)
    }

    fn deny_width(&self) -> f64 {
        button_width(&tr!("agent-approval-deny"))
    }

    fn second_width(&self, second: Second) -> f64 {
        button_width(&second.title())
    }

    fn text_height(&self, text: &str, width: f64) -> f64 {
        let font = NSFont::systemFontOfSize(NSFont::smallSystemFontSize());
        let room = NSSize::new((width - LABEL_PADDING * 2.0).max(1.0), 1.0e6);
        // SAFETY: The attributes are a font under its own key.
        let bounds = unsafe {
            NSString::from_str(text).boundingRectWithSize_options_attributes_context(
                room,
                NSStringDrawingOptions::UsesLineFragmentOrigin,
                Some(&attributes(&font)),
                None,
            )
        };
        bounds.size.height.ceil()
    }
}

impl super::ApprovalBar {
    /// Whether the Swift bar last said this confirmation's text does not all show.
    pub(super) fn swift_finds_cut_off(&self) -> bool {
        self.report
            .get()
            .is_some_and(|report| report.shown == self.confirmation.get() && !report.fits)
    }
}

impl WindowController {
    /// The Swift bar, or `None` to use the AppKit one.
    pub(super) fn make_swift_approval_bar(&self) -> Option<SwiftView> {
        if !crate::swift_ui::enabled() {
            return None;
        }
        let controller = Weak::from_retained(&self.retain());
        let empty = ApprovalBarSnapshot {
            shown: 0,
            text: String::new(),
            per_site: false,
            cut_off: true,
            armed: false,
            stacked: false,
            column: false,
            max_lines: 0,
        };
        crate::swift_ui::make_approval_bar_view(&empty, move |action| {
            if let (Some(controller), Action::Approval { action }) = (controller.load(), action) {
                controller.perform_approval(action);
            }
        })
    }

    pub(super) fn update_swift_approval_bar(&self) {
        let Some(bar) = self.ivars().approval_bar.get() else {
            return;
        };
        let super::Face::Swift(view) = &bar.face else {
            return;
        };
        let arrangement = bar.arrangement.get();
        let max_lines = if arrangement.stacked {
            STACKED_MAX_LINES
        } else {
            MAX_LINES
        };
        view.update(&ApprovalBarSnapshot {
            shown: bar.confirmation.get(),
            text: bar.text.borrow().clone(),
            per_site: bar.per_site.get(),
            cut_off: bar.cut_off.get(),
            armed: bar.hold.armed(),
            stacked: arrangement.stacked,
            column: arrangement.column,
            max_lines: u32::try_from(max_lines).unwrap_or(u32::MAX),
        });
    }

    fn perform_approval(&self, action: ApprovalAction) {
        let Some(bar) = self.ivars().approval_bar.get() else {
            return;
        };
        match action {
            ApprovalAction::Fit {
                shown,
                width,
                height,
                fits,
            } => {
                bar.report.set(Some(Report {
                    shown,
                    width,
                    height,
                    fits,
                }));
                self.wait_again_if_allow_appeared();
            }
            ApprovalAction::Press { shown, choice } => {
                let size = bar.placed.get().0.size;
                let state = State {
                    shown: bar.confirmation.get(),
                    armed: bar.hold.armed(),
                    cut_off: bar.cut_off.get(),
                    report: bar.report.get(),
                    width: size.width,
                    height: size.height,
                };
                let target = bar.shown.borrow().clone();
                let Some((session, approval)) = target else {
                    return;
                };
                if !state.takes(shown, &choice) {
                    return;
                }
                match choice {
                    ApprovalChoice::Deny => {
                        crate::agent::resolve_approval(session, &approval, false);
                    }
                    ApprovalChoice::Allow => {
                        crate::agent::resolve_approval(session, &approval, true);
                    }
                    ApprovalChoice::Read => crate::chat::reveal(session),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Report, State};
    use crate::swift_ui::contract::ApprovalChoice;

    fn ready() -> State {
        State {
            shown: 2,
            armed: true,
            cut_off: false,
            report: Some(Report {
                shown: 2,
                width: 600.0,
                height: 40.0,
                fits: true,
            }),
            width: 600.0,
            height: 40.0,
        }
    }

    #[test]
    fn no_press_is_taken_before_the_wait_or_for_another_confirmation() {
        for choice in [
            ApprovalChoice::Deny,
            ApprovalChoice::Allow,
            ApprovalChoice::Read,
        ] {
            assert!(ready().takes(2, &choice));
            assert!(!ready().takes(1, &choice));
            let waiting = State {
                armed: false,
                ..ready()
            };
            assert!(!waiting.takes(2, &choice));
        }
    }

    #[test]
    fn allowing_needs_both_sides_to_find_that_the_text_fits() {
        let report = ready().report.unwrap();
        let refused = [
            State {
                cut_off: true,
                ..ready()
            },
            State {
                report: None,
                ..ready()
            },
            State {
                report: Some(Report {
                    fits: false,
                    ..report
                }),
                ..ready()
            },
            State {
                report: Some(Report { shown: 1, ..report }),
                ..ready()
            },
            State {
                width: 400.0,
                ..ready()
            },
            State {
                height: 56.0,
                ..ready()
            },
        ];
        for state in refused {
            assert!(!state.takes(2, &ApprovalChoice::Allow));
            assert!(state.takes(2, &ApprovalChoice::Deny));
        }
    }
}
