# Architecture

Noctis is one Rust executable. Its screens are written in SwiftUI and linked into it as static libraries; the browser itself (WebKit, tabs, spaces, agents, the terminal) and the windows are Rust, through objc2. This document says which side owns what and the rules at the boundary. The look of the screens is in [DESIGN.md](../crates/shell-macos/swift/DesignSystem/DESIGN.md).

## Who owns what

- **Rust** keeps all state and decisions: tabs, spaces, settings, sessions, `WKWebView` and its delegates, policy, agent, downloads, extensions, the terminal surface, and the event entry (`NoctisApplication`, the window class, `sendEvent`).
- **Swift** owns what is drawn and how it is interacted with: views, layout, focus inside a view, animation, hover, drags and text being edited.
- Web views and the terminal surface are AppKit views owned by Rust. Swift never re-parents, clips or recreates them: a web view has to stay in a real window, at a position and scale the agent's input code knows.
- Rust makes the windows, places each screen in them, and draws what a screen sits on or around: the window's frame, the page container, dividers, menus.

## Layout

| Path | What |
|---|---|
| `crates/shell-macos/swift/DesignSystem/` | Tokens, styles and components (`DESIGN.md`) |
| `crates/shell-macos/swift/UI/Sources/` | Screens (module `NoctisUI`) and the bridge |
| `crates/shell-macos/swift/UI/Bridge/` | C header of the functions Rust exports to Swift |
| `crates/shell-macos/swift/UI/Generated/Contract.swift` | Generated from `src/swift_ui/contract.rs` by `cargo test`; committed |
| `crates/shell-macos/swift/Translate.swift`, `Assistant.swift` | C functions over Apple's Swift-only APIs (translation, on-device model), used by `translate.rs` and `assistant.rs` |
| `crates/shell-macos/src/swift_ui/` | Bridge (`mod.rs`), contract, and the settings snapshot |
| `src/**/swift.rs`, `src/window/*_swift.rs` | The Rust side of one screen: builds its snapshot and runs its actions |

`build.rs` compiles both modules with Xcode's `swiftc` (Swift 6, main-actor isolation by default) and rebuilds a module only when a hash of its inputs and flags changes.

## Bridge rules

1. **Values in, actions out.** Rust sends a snapshot (a plain value) to make or update a screen. Large screens also take small updates for the parts that changed, named by stable IDs, so a tab's new title does not redraw the list. Swift sends typed actions. Both are JSON in the shapes declared once in `contract.rs`; the same macro emits the serde types and the Swift `Codable` types, so the two sides cannot drift apart.
2. **Actions never run inside Swift's call.** `noctis_ui_action` only queues; the queue is drained on a later turn of the main run loop, one item at a time with no borrow held. Swift may therefore send from anywhere, including from layout, focus changes or while Rust is updating it.
3. **Rust calls Swift only through `defer_to_swift`**, which goes through the same queue, so calls and actions keep their order. The one synchronous call is creating a view, which happens before the view is in any window and touches no Rust state. Code that holds a `RefCell` borrow must not call into Swift in any other way.
4. **The queue keeps going in nested run loops.** It is drained by a block on the main run loop in its common modes (`CFRunLoopPerformBlock`), not on the main operation queue, which does not run while one of its own operations is inside a modal alert, menu tracking or a live resize. If an item opens such a loop, the items after it, and anything queued meanwhile, run inside it, in queue order and once each; an item must not hold a borrow across a call that may run a nested loop, as with AppKit event handlers.
5. **Requests are numbered and answered exactly once, by the view that asked.** `ask` gives a request number; the first `Answer` for it from the view it was asked through runs the callback, and answers from other views or later answers are ignored. Rust ends requests itself: `cancel` withdraws one (its page or tab went away), and `close_view`, or dropping the `SwiftView` handle with whatever owns it (pane, tab, window), closes the view, ignores its later actions and denies its requests. `noctis_ui_view_closed`, sent when the Swift host is freed, is the last resort.
6. **Panics stop at the boundary.** Every `extern "C"` function and every queued action runs inside `catch_unwind`; a panic is logged and the call returns its fallback (no action, an empty string, a null view). An action that cannot be decoded is logged and dropped. Swift-side traps are not recoverable, so Swift code decodes with `try?` and never force-unwraps data from Rust.
7. **Strings come from Fluent.** `build.rs` turns `locales/en/*.ftl` into a Swift `L10n` enum: a property per message, a function with one parameter per Fluent variable. A missing key fails the Swift build. Lookups go through `noctis_ui_text`, so Fluent is the only catalog and every language falls back the same way everywhere. Text that combines several values arrives from Rust already formatted.
8. **Pass views, not controllers.** Objects defined with `define_class!` cross only as `NSView`/`NSObject`; Swift never sees `WindowController`.
9. **Menu commands stay in Rust.** Menu items have no target: the responder chain reaches the window's controller, or the app controller, which forwards to the front window's controller. Swift views do not implement those selectors, so focus in a SwiftUI view does not change who answers them. Editing commands (copy, paste, undo) are left to the responder chain and the focused field.
   Swift screens send menu-like operations as `Action::Run { command }`. The bridge runs them in the window that holds the view (`CommandOwner`, kept weakly when the view is registered), never the front window, and drops them once that window is gone; `WindowController::perform` checks `command_enabled` (including what private windows allow) before running any command, whatever sent it.
   Rust makes context menus when they open, from the state at that moment; they are never kept in a snapshot, and their items name what they act on by ID, not by position.
10. **Glass and appearance.** Glass inside an `NSHostingView` keeps the look it was first drawn with when the appearance changes. A screen that uses glass sets `rebuildsOnAppearance` on its `SwiftScreenHost`, which makes the hosting view again on an appearance change; state lives in the screen's model, outside the hosting view, so nothing is lost. Screens without glass leave it off.
11. **Height follows width.** `SwiftScreenHost` measures its content at the width AppKit gives it, so wrapped text gets the height it needs inside AppKit stacks. It measures with a second copy of the content, so use it only for small screens whose views have no side effects when made, never for long lists or views that start work.

## Requirements the screens keep

These hold for every screen. Most protect the user from a page, an extension or an agent, so a change to a screen keeps them, with their tests.

- When a screen cannot be made, nothing is allowed in its place: a confirmation counts as cancelled or denied.

Confirmations

- Irreversible confirmations: Return and Esc both cancel; the confirming button has no key equivalent and is marked destructive.
- Granting sheets (site permission, extension install, agent connection): Return and Enter do nothing, Esc denies, and initial focus is never on Allow.
- A confirmation shows all of what is approved. If it does not fit, that surface does not offer Allow and leads to one that shows it all; it is measured after layout and again when the size changes.
- Scrolling confirmation text shows a visible scroll bar and a mark that more follows.
- A new question on the page bar takes no input for 0.6 s.
- A button answers the question it was drawn with, never "the current one". A menu item acts on the site and extension it names.
- Every request is answered exactly once, also when the sheet has no window, the tab closes or the page goes away; the answer is then cancel or deny.
- Shortened text says so: long pastes state how much more there is and show the end.

Pages and tabs

- Page dialogs and login sheets are shown only over the visible tab (or Split View partner) they belong to, wait otherwise, and are dropped when the page changes.
- Each dialog names the site that asked; from the second dialog the user can stop the page from showing more.
- A question about a hidden agent tab offers Show Tab.
- Names, titles, realms and manifest text pass `untrusted_line` before any native label.

Address display

- The address field, lock, preview header and permission controls use the committed address, never `WKWebView.url`.
- The end of the host always stays visible; the shortened form is drawing only.
- When editing ends or the page changes, the field shows the page's address again.
- A blank window a page opened is not shown as the new tab page.

Focus and input

- Focus moves to the page only after the Return key event has ended. Only a real click or key switches Split View panes.
- The window sees each real mouse and key event before WebKit and reports it, so the agent stops when the user takes over. The agent's own events are told apart.
- The web view's position and scale stay known to the agent's input code; overlays do not cover the page unnoticed.

Private windows

- Closing the last private window clears what belongs to it. Private windows have no saved state, recent list, suggestions, terminal or agent features.
