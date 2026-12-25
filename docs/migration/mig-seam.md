_This document is removed when the migration of the UI to Swift is complete._

# Where the Rust/Swift seam goes in Noctis

Scope: `crates/shell-macos/src` at f99f7e1 (166 files, 81,111 lines). Paths below are relative to it.

## Answer

1. **Seam: option 2, a Rust engine layer with a Swift UI.** Rust keeps the model, web views, WebKit delegates, policy, agent and terminal surface. Swift owns everything drawn around them. They exchange value snapshots, typed actions and requests with exactly-once answers.
2. **Rollout: in place.** The Rust executable stays and hosts Swift screens from a static library. The window chrome (toolbar, address bar, sidebar, overlays) is replaced as one unit behind a flag, not piece by piece.

Both depend on a linking and focus spike that has not been run.

**Basis.** Everything here comes from reading: source, git log, `otool -L` on the existing debug binary, and the prototype's source. Nothing was built, linked, launched or tested. Statements marked *(inferred)* are conclusions I did not verify.

## 1. Ownership today

**The source of truth is Rust structs plus the live `WKWebView`, not the chrome views.**

| State | Owner |
|---|---|
| Tabs | `Tab` (`window/mod.rs:311-345`): web view, favicon, pending restore, pinned, folder, agent flags. Held in `TabList` (`window/tab_list.rs`) |
| Tab order, folders, groups | pure `Layout` in `crates/core/src/tab_layout.rs` |
| URL, title, loading, back/forward, audio | the `WKWebView`; 7 observed keys (`window/mod.rs:265`) |
| Window state | `Ivars` (`window/mod.rs:362-520`), about 95 fields that mix model, view handles and animation counters |
| Spaces, profiles | `space.rs` registry |
| Session | `session.rs`; `snapshot_tab` (`window/tabs.rs:101`) reads the web view's interaction state |
| Agent conversations, approvals | `agent/mod.rs` `SESSIONS`; the chat only renders them |
| Settings | user defaults through `window/settings.rs` |

`WindowController` (`window/mod.rs:599-3083`) is the knot. One class is the navigation delegate, UI delegate, KVO observer, window, toolbar, menu and text-field delegate, and the target of about 220 action selectors.

**What reads state back out of views** (a short list, so the model does not have to be extracted from views):

- `currentEditor()` decides whether the address may be overwritten (`window/tabs.rs:953-959`, `window/address_bar.rs:198`).
- `isHidden()` is used as "is it open" in about 19 places (find bar, sidebar, new tab page, drag).
- `firstResponder` is read for focus return (`window/focus_return.rs`).
- Key window, window frame, `contentLayoutRect` and the page container's frame are read for layout, input and saved sessions.
- The list's scroll offset is read in `window/sidebar_order.rs`.
- Sender tags and `representedObject` carry tab ids.
- The approval bar measures its text to decide whether Allow is offered.

**The refresh model is coarse.** KVO is coalesced (`window/mod.rs:1184`, `1255`), but `refresh_active_tab_info` (`window/tabs.rs:917`) then calls about 14 refresh functions, and `refresh_tab_list` (`window/sidebar.rs:694`) rewrites every row.

## 2. Classification

- **ENGINE:** WebKit, AppKit event or process behavior with no visible chrome.
- **MODEL:** state, rules, persistence, text.
- **VIEW:** chrome.

| | ENGINE | MODEL | VIEW |
|---|---:|---:|---:|
| Lines | 23,217 (28.6%) | 23,344 (28.8%) | 34,550 (42.6%) |

By file, labeled with a class when at least 80% of the lines belong to it:

| Class | Files | Lines |
|---|---:|---:|
| ENGINE | 27 | 9,989 |
| MODEL | 21 | 7,260 |
| VIEW | 61 | 25,387 |
| MIXED | 57 | 38,475 |

- The per-file splits are my judgment, informed by a function-level scan of API use. Treat the totals as accurate to several points, not to the line.
- Tests are counted inside each file.
- 57% of the crate is engine or model.
- The hardest file is `window/mod.rs`: about 950 engine, 1,000 model and 1,764 view lines in one class.
- `chat/mod.rs` is about 77% view, but its transcript is a web view. That web view and its navigation policy can stay in Rust.

The full table is in the appendix.

## 3. How the layers call each other

### Engine and agent into views

| Area | Calls |
|---|---|
| Approvals | `agent/mod.rs:892` shows the approval bar, `:895` reveals the chat, `:986` hides the bar, `:866` takes a label from the chat |
| Agent tools | `agent/exec.rs:660` front controller, `:793` load pending tab, `:853` set operating, `:1746` close tab, `:1905` open background tab |
| Emulation | `agent/devtools.rs:105, 806, 815, 825` into `window/responsive.rs:581`, which sets state and then refreshes the bar and layout |
| Agent input | `agent/input.rs:235-262, 685-734` needs the web view in a real window: window number, key status, coordinates |
| Client connections | `agent/clients.rs:1106, 1164, 1245` refresh the settings pane, `:1218` spaces changed, `:1320` alert |
| Page dialogs, login | `prompts.rs:333-430`; dialogs are held until their tab is shown |
| Extensions | `window/extension_bridge.rs` answers WebKit's synchronous getters; `ask_permission` presents a sheet |
| Downloads | `downloads.rs:1297` changed, `:1481` modal alert |
| Security | `security.rs:415-515` certificate exception alerts |
| Terminal | `terminal.rs:556` modal paste confirmation, plus calls to the controller for title, attention and close |
| Peek | `window/peek.rs`: navigation policy and card view are in one file |
| Pop-ups | `window/popups.rs`: `allows_popup` must answer inside `createWebView`; the blocked list is a menu |

Dialogs total 7 `runModal` sites and about 47 sheet presentations. `swipe/*` calls no view code.

### Views into the engine

- Rows and buttons find their controller through `controller_for_view` and call its methods directly.
- The approval bar and the chat both end in `agent::resolve_approval` (`agent/mod.rs:940`).
- `BrowserWindow.sendEvent` calls `notify_user_interaction` (`window/mod.rs:561`), which stops the agent when the user acts and feeds pop-up gating.

### Shapes that already fit a seam

- `agent::Update` with `set_observer` (`agent/mod.rs:111-143`): the agent publishes changes and the chat renders them.
- `crates/core/src/sidebar_rows.rs`: produces a plain `Vec<Row>` for the sidebar.
- `settings_sections(pane)` (`window/settings_panes.rs:32`): describes panes as sections and rows, though the rows hold AppKit controls today.

## 4. Interface inventory for option 2

Counts are estimates from the selectors and refresh functions.

### State snapshots: about 20 groups, 120 fields, plus about 40 settings values

| Group | Contents |
|---|---|
| Window | kind, title, active, full screen, column visibility and sizes |
| Spaces and profiles | id, name, key, color, order, current, collapsed, busy, unseen |
| Sidebar | ordered rows (core `Row`), folders, site stacks |
| Tab, per id | title, display URL, favicon, loading, audio, muted, pinned, asleep, agent busy, split role |
| Toolbar | address text, security state, back/forward, loading, bookmark, zoom, translation, blocker, blocked pop-ups, password, store button |
| Split and responsive | pair, ratio; device, size, scale |
| Find | query, index, count |
| Approval | request id, tab, text, whether it is per site |
| Dialog queue | request id, kind, host, message, buttons, default, stop offer |
| Downloads | records, progress |
| Extensions | buttons, badges, pinned, permissions |
| Chat | sessions, input state, model and effort, attachments, prompts |
| Terminals | strip items, selected, attention |
| Suggestions and palette | results for a query id |
| Small notices | link status, copy notice |
| New tab page | shortcuts, recently closed |
| Settings | values, site permissions, filter lists, clients |
| Library | paged history and bookmarks |
| Recipes, widgets | lists and run state |
| Tour | steps and choices |

**Opaque views Rust hands over:** the page container per window (split hosts, reader, inspector slot and peek web view stay inside it), the terminal surface, and the chat transcript web view.

### Actions: about 220 selectors today, roughly 120-150 typed actions

| Group | Examples |
|---|---|
| Navigation | open address, back, forward, reload, stop, zoom, find |
| Tabs | open, close, select, move, pin, mute, sleep, duplicate, reopen |
| Folders, stacks, split | create, rename, collapse, pair, swap, set ratio |
| Spaces, profiles | switch, add, edit, reorder, delete |
| Page tools | reader, translate, screenshot, responsive, picture in picture |
| Agent | send, cancel, new session, choose model, answer approval |
| Terminal | new, select, close, run |
| Settings | set value, add or remove item (about a third of today's selectors) |
| Layout commits | column width, sidebar width, compact mode |
| Answers | reply to request *id* |

### What needs a synchronous answer

| Direction | Cases | Handling |
|---|---|---|
| Swift asks, answerable from the last snapshot | menu and toolbar validation, drop validity, context menu contents, accessibility values | no crossing |
| Swift asks Rust | address resolution, localized strings, close and quit checks | pure functions; close and quit reply later through `terminateLater` or a second close |
| WebKit asks the engine | `createWebView`, extension tab and window getters, terminal input method calls | **must never wait for Swift** |
| Engine asks the UI | alerts, login, permissions, file panels, certificate exceptions, approvals, client connections, paste, close | request id, exactly one answer, deny if the UI disappears |

Extension getters need window frame, state and focus. The engine should read these from `NSWindow` itself. The 7 `runModal` sites must become requests or stay native in Rust.

## 5. Can the build host Swift screens?

**Probably yes; the mechanism is already in use for non-visual code.**

- `build.rs` compiles two Swift files with Xcode's `swiftc` into a static library and links it. The bridge is `@_cdecl` functions, C strings and callbacks on the main queue.
- The debug binary links FoundationModels, which `build.rs` never names. Swift autolinking therefore works through the nix linker.
- The nix SDK contains `SwiftUI.framework` and `SwiftUICore.framework`.
- A function returning a retained `NSView *` that wraps an `NSHostingView` should work with this setup *(inferred)*.

**The spike should check:**

- SwiftUI and SwiftUICore linking under nix, including "not an allowed client" errors.
- `@Observable` macros and default main-actor isolation through `xcrun swiftc`.
- `@objc` classes that are referenced only by name surviving in the static archive.
- `cargo test` binaries, which link the same library.
- Resource bundles, since `scripts/bundle.sh` rejects libraries outside `/usr/lib` and `/System`.
- Focus moving between a SwiftUI field, an AppKit field and the web view.
- Incremental build time with a multi-module Swift package.

## 6. Hazards

1. **`RefCell` re-entrancy.** The crate has 380 `.borrow()` and 331 `borrow_mut()` calls. Several hold a borrow while touching views:
   - `layout_tab_views` (`window/layout.rs:175`)
   - `set_agent_operating` (`window/tabs.rs:736`), with a mutable borrow
   - `activate_tab` (`window/tabs.rs:788`)
   - `refresh_tab_list` (`window/sidebar.rs:694`)

   A Swift view that calls back during layout, focus change or `onChange` can hit a borrowed cell. That panics, and a panic leaving an `extern "C"` function aborts the app. No boundary catches panics today: the only `catch_unwind` under `crates/` is at `window/held_mouse_button.rs:99`, on a deliberate test panic. Rule: Swift actions are queued, snapshots are values, and Rust never calls Swift while borrowed. The prototype shows none of this, because its state lives in Swift.
2. **UI guarantees that are security fixes.** These live in view code and disappear silently in a rewrite under *any* option:
   - `approval_bar.rs`: 0.6 s input delay, and no Allow when the text does not fit
   - `prompts.rs`: exactly-once completion, dialogs held for hidden tabs, stop offer
   - `sheet_gate.rs` and the no-default-button, cancel-by-default and close-on-Escape helpers
   - host elision (`address_bar.rs`), `untrusted_line` and `display_text`
   - checks that an agent-operated tab cannot choose "continue" (`window/mod.rs:811-866`)
   - extension permission prompts where Return and Escape deny
3. **The event path.** `NoctisApplication` drops key events WebKit returns from agent input and gates actions under sheets. `BrowserWindow.sendEvent` records user activity. SwiftUI must not bypass either, so keep both classes in Rust.
4. **Agent input depends on the view hierarchy.** Web views must stay in a real window behind the active one. SwiftUI must not re-parent, clip away or recreate the page container.
5. **Passing `define_class!` objects to Swift.** They can cross as `NSView` or `NSObject`, but Swift does not see their methods without a hand-written header. Pass only opaque views, never `WindowController`.
6. **Observation granularity.** One large snapshot would redraw everything on each title change. Send per-tab and per-group updates with stable ids, and keep hover, drag and text editing local to Swift.
7. **Menus and responder chain.** The menu uses 84 selectors resolved by forwarding to the front controller. A focused SwiftUI field changes who answers. Route menu commands as typed actions, and leave editing commands to the responder chain.
8. **Localization.** 1,113 Fluent keys in 10 languages, checked by Rust tests. Keep Fluent as the only catalog, look strings up through one function, and generate Swift key constants so a missing key fails the build. Confirmation text should arrive already formatted.
9. **Glass and focus details seen in the prototype.** Glass keeps its old appearance until the hosting view is rebuilt, fields that do not exist yet need deferred focus, and hit testing needs a pass-through host.
10. **Two compilers under nix.** Swift comes from Xcode, not nix, so its version is not pinned.

## 7. Seam options compared

| | 1. Swift owns AppKit and WebKit | 2. Rust engine, Swift UI |
|---|---|---|
| **End quality of UI** | Equal ceiling. KVO feeds `@Observable` directly, with no snapshot delay | Equal ceiling, since all glass, motion and text input is Swift. Needs fine-grained updates; live drags must stay local |
| **Risk of losing security fixes** | High. Re-ports navigation policy, pop-ups, downloads, extensions and agent execution, and drops their Rust tests | Lower. That code stays put. The view-side guarantees in hazard 2 are still at risk |
| **Long-term maintainability** | One language for Apple APIs, no `unsafe` objc2. But agent and model stay in Rust, so `agent/exec.rs` needs a wide *bidirectional* interface to drive web views from Swift | Two languages with one narrow interface. Keeps objc2 and private WebKit calls in Rust. The interface needs an owner and tests |
| **Ship and test incrementally** | Poor. Web view ownership moves in one step, because tabs, delegates and agent share it | Good. The engine works under old and new chrome |

**Evidence on the security column.** Since 2026-12-24, 81 commits touched `crates/`. Spreading changed lines in this crate by the class shares above puts about 45% in engine, 37% in model and 19% in view. The most-touched files are `window/mod.rs` (20 commits), `agent/exec.rs` (11) and `window/tabs.rs` (9). This is all work since that date, not only security fixes.

**The point against option 1 that matters most** is not the port itself. The agent stays in Rust in both options and calls web views constantly (script evaluation, input, capture, tab control). Option 1 puts the seam through that traffic. Option 2 puts it where traffic is mostly "state changed" and "user chose".

### Shape of option 2

- Split `WindowController` in Rust first, into an engine controller and a view layer, with one trait for events out and requests to the UI. This has value even before any Swift exists.
- Keep `NoctisApplication`, the `NSWindow` subclass and its event hook in Rust. Swift supplies the content view, toolbar and appearance.
- Swift never receives a `WKWebView` or a delegate, only the opaque container.
- Rust decides *whether* to ask, the text, and the safe default. Swift decides how it looks, and must implement the hazard 2 list with its own tests.

## 8. Rollout options compared

| | In place | New app beside the old |
|---|---|---|
| **End quality of UI** | Same end state if the chrome is replaced as one unit. Mixed styles appear during the transition | Clean from the first day; no transitional constraints |
| **Risk of losing security fixes** | Low. One engine and one set of tests; each fix reaches both chromes | Higher if the engine is forked. Low only if both apps share the engine crate, which needs the same split first |
| **Long-term maintainability** | Leaves a Rust `main`. Old views must be deleted as each screen lands | No leftovers, but a second bundle ID, data folder, permissions and release path until the switch |
| **Ship and test incrementally** | Each screen ships alone and can be reverted | Nothing reaches users until parity |

**Limit of piecemeal replacement.** Glass parts morph only inside a shared `GlassEffectContainer`, and the prototype uses one full-window SwiftUI layer for that. The toolbar, address bar and overlays therefore cannot be swapped one at a time without losing the effect.

**Suggested order:**

1. Linking and focus spike.
2. Engine/view split of `WindowController`, with no visible change.
3. Self-contained screens: settings, tour, history and bookmarks, new tab page.
4. Dialogs and approvals, with tests for the guarantees.
5. Window chrome as one unit behind a flag: sidebar, toolbar, address bar, palette, overlays.
6. Delete the old views. Moving `main` to Swift is optional.

## 9. Recommendations and what would change them

### Seam: option 2

Evidence that would move it toward option 1:

- Snapshot updates measurably drop frames or delay typing, dragging or space swipes after updates are made fine-grained.
- The list of synchronous calls from Swift into Rust keeps growing past the few in section 4.
- A needed WebKit feature is available only to Swift.
- The glass design needs SwiftUI to own the web view, for example for scroll-edge effects that do not work with an opaque container.
- The agent layer itself is moved out of Rust, which removes the main argument.

### Rollout: in place

Evidence that would move it toward a separate app:

- The spike fails: SwiftUI does not link under nix, or focus, input method or appearance bugs in mixed windows cannot be fixed.
- Old and new chrome cannot coexist behind a flag because they need different window configurations.
- The new design drops enough features that parity is not the goal.

If that happens, the separate app should still share the engine crate rather than fork it.

## 10. Not checked

- Any runtime behavior: linking, frame rate, focus, accessibility.
- `crates/core`, `storage` and `agent` beyond the modules named here.

## Appendix: per-file classification

Columns are estimated lines.

| File | Lines | Class | ENGINE | MODEL | VIEW |
|---|---:|---|---:|---:|---:|
| `agent/capture.rs` | 841 | MIXED | 560 | 281 |  |
| `agent/client_config.rs` | 365 | MODEL |  | 365 |  |
| `agent/clients.rs` | 1590 | MIXED | 300 | 1240 | 50 |
| `agent/cookies.rs` | 262 | MIXED | 150 | 112 |  |
| `agent/devtools.rs` | 1285 | MIXED | 800 | 485 |  |
| `agent/exec.rs` | 2603 | MIXED | 1350 | 1253 |  |
| `agent/flows.rs` | 730 | MIXED | 200 | 530 |  |
| `agent/frames.rs` | 572 | ENGINE | 470 | 102 |  |
| `agent/input.rs` | 756 | ENGINE | 756 |  |  |
| `agent/inspect.rs` | 234 | ENGINE | 234 |  |  |
| `agent/mod.rs` | 1439 | MODEL |  | 1439 |  |
| `agent/process.rs` | 520 | ENGINE | 520 |  |  |
| `agent/program.rs` | 494 | MIXED | 300 | 194 |  |
| `agent/requests.rs` | 420 | MIXED | 200 | 220 |  |
| `agent/server.rs` | 383 | ENGINE | 383 |  |  |
| `agent/space_offer.rs` | 262 | VIEW |  | 27 | 235 |
| `agent/translate.rs` | 380 | MIXED | 80 | 300 |  |
| `agent_prompts.rs` | 247 | MODEL |  | 247 |  |
| `agent_recipes.rs` | 467 | MODEL |  | 467 |  |
| `app.rs` | 539 | MIXED | 209 | 330 |  |
| `assistant.rs` | 105 | ENGINE | 105 |  |  |
| `chat/mod.rs` | 1886 | MIXED | 106 | 330 | 1450 |
| `cocoa.rs` | 396 | MIXED | 230 |  | 166 |
| `content_blocker.rs` | 469 | MIXED | 230 | 239 |  |
| `content_filters.rs` | 445 | MIXED | 200 | 245 |  |
| `downloads.rs` | 1750 | MIXED | 1150 | 560 | 40 |
| `extensions/install.rs` | 730 | MIXED | 330 | 400 |  |
| `extensions/mod.rs` | 1095 | MIXED | 650 | 445 |  |
| `extensions/purge.rs` | 215 | ENGINE | 215 |  |  |
| `favicon_cache.rs` | 183 | MODEL |  | 183 |  |
| `find_bar.rs` | 201 | VIEW |  |  | 201 |
| `https_only.rs` | 563 | MIXED | 350 | 213 |  |
| `i18n.rs` | 315 | MODEL |  | 315 |  |
| `library.rs` | 1153 | MIXED |  | 393 | 760 |
| `link_status.rs` | 91 | VIEW |  |  | 91 |
| `main.rs` | 103 | ENGINE | 103 |  |  |
| `menu.rs` | 907 | VIEW |  |  | 907 |
| `notifications.rs` | 566 | ENGINE | 480 | 86 |  |
| `page_url.rs` | 471 | MIXED | 300 | 171 |  |
| `pdf.rs` | 51 | ENGINE | 51 |  |  |
| `profile.rs` | 88 | MODEL |  | 88 |  |
| `profile_removal.rs` | 277 | MIXED | 180 | 97 |  |
| `prompts.rs` | 799 | MIXED | 520 | 89 | 190 |
| `reader/mod.rs` | 545 | MIXED | 250 | 295 |  |
| `scripts.rs` | 720 | ENGINE | 720 |  |  |
| `security.rs` | 552 | MIXED | 400 | 52 | 100 |
| `session.rs` | 678 | MODEL |  | 678 |  |
| `sheet_gate.rs` | 89 | VIEW |  |  | 89 |
| `shortcuts.rs` | 216 | MODEL |  | 216 |  |
| `site_data.rs` | 360 | MIXED | 170 |  | 190 |
| `site_permissions.rs` | 422 | MODEL |  | 422 |  |
| `site_permissions_window.rs` | 653 | VIEW |  | 53 | 600 |
| `sleep_guard.rs` | 70 | ENGINE | 70 |  |  |
| `space.rs` | 668 | MODEL |  | 668 |  |
| `suggestions.rs` | 392 | VIEW |  | 52 | 340 |
| `swipe/cover.rs` | 308 | ENGINE | 308 |  |  |
| `swipe/mod.rs` | 111 | ENGINE | 111 |  |  |
| `swipe/snapshots.rs` | 604 | ENGINE | 604 |  |  |
| `swipe_shadow.rs` | 117 | ENGINE | 117 |  |  |
| `terminal.rs` | 1983 | ENGINE | 1800 |  | 183 |
| `terminal_restore.rs` | 314 | MODEL |  | 274 | 40 |
| `terminal_settings.rs` | 277 | MODEL |  | 277 |  |
| `terminal_themes.rs` | 340 | MODEL |  | 340 |  |
| `tour/mod.rs` | 622 | VIEW |  |  | 622 |
| `tour/pages.rs` | 831 | VIEW |  |  | 831 |
| `tour/preview.rs` | 256 | VIEW |  |  | 256 |
| `translate.rs` | 141 | ENGINE | 141 |  |  |
| `ui.rs` | 711 | VIEW |  | 71 | 640 |
| `ui/button.rs` | 255 | VIEW |  |  | 255 |
| `ui/field.rs` | 387 | VIEW |  |  | 387 |
| `ui/form.rs` | 521 | VIEW |  |  | 521 |
| `ui/gallery.rs` | 988 | VIEW |  |  | 988 |
| `ui/help_button.rs` | 97 | VIEW |  |  | 97 |
| `ui/hover.rs` | 97 | VIEW |  |  | 97 |
| `ui/icon_button.rs` | 345 | VIEW |  |  | 345 |
| `ui/list_row.rs` | 202 | VIEW |  |  | 202 |
| `ui/multiline_field.rs` | 89 | VIEW |  |  | 89 |
| `ui/reveal.rs` | 150 | VIEW |  |  | 150 |
| `ui/row.rs` | 48 | VIEW |  |  | 48 |
| `ui/tokens.rs` | 149 | VIEW |  |  | 149 |
| `user_profile.rs` | 148 | MODEL |  | 148 |  |
| `webkit.rs` | 696 | ENGINE | 696 |  |  |
| `window/ad_blocks.rs` | 177 | MIXED | 80 | 97 |  |
| `window/address_bar.rs` | 691 | VIEW |  | 131 | 560 |
| `window/address_suggestions.rs` | 691 | MIXED | 81 | 500 | 110 |
| `window/agent_client_settings.rs` | 493 | VIEW |  | 53 | 440 |
| `window/agent_prompt_settings.rs` | 426 | VIEW |  |  | 426 |
| `window/approval_bar.rs` | 392 | VIEW |  | 62 | 330 |
| `window/bookmarks.rs` | 94 | VIEW |  |  | 94 |
| `window/browser_import.rs` | 405 | MIXED |  | 190 | 215 |
| `window/chat_column.rs` | 353 | VIEW |  | 43 | 310 |
| `window/context_menu.rs` | 189 | MIXED | 110 |  | 79 |
| `window/cookie_consent.rs` | 86 | ENGINE | 86 |  |  |
| `window/copy_notice.rs` | 217 | MIXED |  | 57 | 160 |
| `window/downloads_button.rs` | 518 | VIEW |  | 48 | 470 |
| `window/downloads_page.rs` | 631 | MIXED | 480 | 151 |  |
| `window/extension_bridge.rs` | 879 | ENGINE | 800 |  | 79 |
| `window/extension_settings.rs` | 752 | VIEW |  | 112 | 640 |
| `window/extension_store.rs` | 41 | VIEW |  |  | 41 |
| `window/extension_toolbar.rs` | 411 | MIXED | 50 | 41 | 320 |
| `window/fading_title.rs` | 128 | VIEW |  |  | 128 |
| `window/favicon.rs` | 227 | ENGINE | 227 |  |  |
| `window/find.rs` | 186 | MIXED | 130 |  | 56 |
| `window/focus_return.rs` | 146 | VIEW |  |  | 146 |
| `window/held_mouse_button.rs` | 103 | ENGINE | 103 |  |  |
| `window/inline_explain.rs` | 303 | MIXED |  | 73 | 230 |
| `window/inspector_slot.rs` | 90 | ENGINE | 90 |  |  |
| `window/layout.rs` | 521 | MIXED | 90 | 31 | 400 |
| `window/list_motion.rs` | 686 | VIEW |  |  | 686 |
| `window/mod.rs` | 3714 | MIXED | 950 | 1000 | 1764 |
| `window/new_tab_page.rs` | 928 | VIEW |  | 48 | 880 |
| `window/new_tab_row.rs` | 298 | VIEW |  |  | 298 |
| `window/page_language.rs` | 340 | MIXED | 180 | 160 |  |
| `window/page_web_view.rs` | 347 | MIXED | 250 |  | 97 |
| `window/palette.rs` | 845 | MIXED |  | 365 | 480 |
| `window/passwords.rs` | 150 | ENGINE | 120 |  | 30 |
| `window/peek.rs` | 630 | MIXED | 400 |  | 230 |
| `window/picture_in_picture.rs` | 110 | ENGINE | 110 |  |  |
| `window/popups.rs` | 260 | MIXED | 90 | 60 | 110 |
| `window/press_drag.rs` | 144 | VIEW |  |  | 144 |
| `window/reader.rs` | 237 | MIXED | 180 |  | 57 |
| `window/recently_closed.rs` | 275 | MIXED |  | 190 | 85 |
| `window/recipe_settings.rs` | 622 | VIEW |  | 102 | 520 |
| `window/recipes.rs` | 242 | MIXED |  | 190 | 52 |
| `window/registry.rs` | 75 | MODEL |  | 75 |  |
| `window/responsive.rs` | 629 | MIXED | 180 | 119 | 330 |
| `window/screenshot.rs` | 287 | MIXED | 130 | 37 | 120 |
| `window/settings.rs` | 353 | MODEL |  | 353 |  |
| `window/settings_panes.rs` | 656 | VIEW |  |  | 656 |
| `window/settings_search.rs` | 224 | VIEW |  |  | 224 |
| `window/settings_window.rs` | 1189 | VIEW |  | 109 | 1080 |
| `window/sidebar.rs` | 922 | VIEW |  |  | 922 |
| `window/sidebar_hover.rs` | 79 | VIEW |  |  | 79 |
| `window/sidebar_order.rs` | 144 | MIXED |  | 110 | 34 |
| `window/sidebar_widgets.rs` | 1473 | MIXED | 73 | 400 | 1000 |
| `window/site_info.rs` | 150 | VIEW |  |  | 150 |
| `window/site_stacks.rs` | 751 | MIXED |  | 340 | 411 |
| `window/site_zoom.rs` | 242 | MIXED | 52 | 190 |  |
| `window/space_dot.rs` | 124 | VIEW |  |  | 124 |
| `window/space_order.rs` | 633 | VIEW |  | 73 | 560 |
| `window/space_strip.rs` | 824 | VIEW |  | 64 | 760 |
| `window/space_swipe.rs` | 510 | VIEW |  |  | 510 |
| `window/space_switch.rs` | 220 | MODEL |  | 180 | 40 |
| `window/spaces.rs` | 1916 | VIEW |  | 296 | 1620 |
| `window/split.rs` | 436 | MIXED |  | 160 | 276 |
| `window/split_address.rs` | 535 | VIEW |  |  | 535 |
| `window/split_sidebar.rs` | 102 | VIEW |  |  | 102 |
| `window/tab_activity.rs` | 175 | VIEW |  |  | 175 |
| `window/tab_drag.rs` | 521 | VIEW |  | 81 | 440 |
| `window/tab_groups.rs` | 624 | MIXED |  | 230 | 394 |
| `window/tab_list.rs` | 199 | MODEL |  | 199 |  |
| `window/tab_menu.rs` | 135 | VIEW |  |  | 135 |
| `window/tab_sleep.rs` | 227 | MIXED | 100 | 127 |  |
| `window/tab_switcher.rs` | 304 | VIEW |  |  | 304 |
| `window/tabs.rs` | 1090 | MIXED | 520 | 440 | 130 |
| `window/terminal_attention.rs` | 101 | MODEL |  | 101 |  |
| `window/terminal_close.rs` | 144 | MIXED |  | 34 | 110 |
| `window/terminal_notify.rs` | 145 | MODEL |  | 145 |  |
| `window/terminal_settings_rows.rs` | 243 | VIEW |  |  | 243 |
| `window/terminal_strip.rs` | 414 | VIEW |  |  | 414 |
| `window/terminals.rs` | 557 | MIXED | 137 | 420 |  |
| `window/toolbar.rs` | 408 | VIEW |  |  | 408 |
| `window/toolbar_button.rs` | 105 | VIEW |  |  | 105 |
| `window/translation.rs` | 615 | MIXED | 230 | 365 | 20 |
| `window/user_activity.rs` | 89 | ENGINE | 89 |  |  |
| `window/widget_drag.rs` | 163 | VIEW |  |  | 163 |
