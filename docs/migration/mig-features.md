_This document is removed when the migration of the UI to Swift is complete._

# Noctis UI migration checklist

User-visible behaviour of the current AppKit UI. Paths are relative to `crates/shell-macos/src/`; `w/` means `window/`; `core/` means `crates/core/`; FEATURES means `docs/FEATURES.md`. **(subtle)** marks what a reimplementation would probably miss. Visual values, agent tool internals and page-security logic are left out.

## 1. Window & toolbar

- [ ] Title bar and toolbar are one row; the title text is hidden but still set (Window menu, Mission Control) — w/toolbar.rs, w/mod.rs, 8355076
- [ ] Order: sidebar toggle, back, forward, reload | centred address bar | extensions, downloads, agent, "…" — w/toolbar.rs
- [ ] Private windows have no agent button — w/toolbar.rs
- [ ] Reload turns into Stop while loading; back/forward are disabled when there is nowhere to go — w/toolbar.rs, 8355076
- [ ] Whole address capsule is clickable, including above and below the text, although NSToolbar caps item height **(subtle)** — ui.rs (OverflowView), 6e3e92b
- [ ] Chrome stays translucent in inactive windows; density changes when the window becomes or stops being main — ui.rs, w/mod.rs
- [ ] Theme change (System/Light/Dark) applies at once to open windows, chrome tints and floating glass; saved and applied before the first window opens **(subtle)** — ui.rs, app.rs, 2655246
- [ ] Floating glass (find bar, link status) stays dark in dark theme over light pages; refreshed on every show and when the window becomes key **(subtle)** — ui.rs (FloatingGlass), ac7baee
- [ ] "…" menu: New Tab, New Window, New Private Window, History, Bookmarks, Downloads, terminal, zoom row, Settings; opens below its button — w/toolbar.rs, 54e88b8
- [ ] "…" zoom row (−, %, +, full screen) works without closing the menu; % follows the active tab each time the menu opens and on each step **(subtle)** — w/toolbar.rs, 6fe99d5
- [ ] "…" terminal item is hidden when Use terminal is off and disabled in private windows — w/toolbar.rs, 610afec
- [ ] ⌘ shortcuts are matched against the menus before the page gets the key, so pages cannot swallow ⌘T/⌘W **(subtle)** — w/page_web_view.rs, 8355076
- [ ] Window frame saved at the end of a live resize and on zoom; not in full screen nor before the window is visible **(subtle)** — w/mod.rs, 30ee707
- [ ] First window uses the last frame; later windows keep the size and are offset; the frame is applied after the content is built **(subtle)** — w/mod.rs, 30ee707
- [ ] Pages are laid out on whole points, otherwise the swipe-back image does not match and shows blank **(subtle)** — w/layout.rs, f347426
- [ ] Web views are resized straight to the final size outside the panel animation; only positions animate **(subtle)** — w/chat_column.rs, w/layout.rs, 668dea1
- [ ] Panels are fitted again on every layout and when the toolbar height changes (restored tabs were cut off at the top) **(subtle)** — w/layout.rs, d1e4f79
- [ ] Title/URL/favicon updates from pages are coalesced to one refresh per run loop pass **(subtle)** — w/mod.rs, 448e206
- [ ] Element full screen (videos) works — webkit.rs, 20405f6
- [ ] Closing the last window quits and keeps the saved session, as Quit does **(subtle)** — app.rs, session.rs, 7d3370d
- [ ] Clicking the Dock icon opens a window when none is open, or brings the first-launch tour forward — app.rs, tour/mod.rs
- [ ] With an auxiliary window (History, Bookmarks) key, browser menu actions go to the front browser window **(subtle)** — app.rs, menu.rs
- [ ] Links/HTML files from other apps open in the frontmost normal window, in a new window if there is none, never in a private one — app.rs, 7f279e1
- [ ] URLs that arrive during launch or the first-launch tour wait and open when it ends **(subtle)** — app.rs, tour/mod.rs
- [ ] A URL on the command line opens in a new tab beside the restored ones — app.rs
- [ ] Restart (language change) relaunches only after quitting is confirmed; cancelling the quit cancels the relaunch **(subtle)** — app.rs, 3b8be34
- [ ] Quit asks for running terminal programs and for unfinished downloads — app.rs, w/terminal_close.rs, downloads.rs
- [ ] Mac does not idle-sleep while a terminal program or agent works (display may); checked every 15 s and on start/finish — sleep_guard.rs, 64a7f6f
- [ ] A page gets the keyboard on finishing loading only when nothing else in the window has it **(subtle)** — w/page_web_view.rs, bc28420
- [ ] A page script's `focus()`/`autofocus` cannot take the keyboard from the address bar, terminal, agent input, other pane or another tab **(subtle)** — w/page_web_view.rs, bc28420
- [ ] Closing settings, link preview or agent column returns focus to where it was, with the edited field's text and selection **(subtle)** — w/focus_return.rs
- [ ] That focus return is skipped if the user moved focus elsewhere meanwhile, and falls back to the page if the old view is gone, hidden or in another tab **(subtle)** — w/focus_return.rs
- [ ] Back/forward swipe shows a kept reduced image when WebKit discarded its own (memory pressure, window resized) **(subtle)** — swipe/snapshots.rs, d697d5c
- [ ] After a swipe the cover comes off once the animation ended and the page painted or finished: at once if it is blank, 0.3 s later if it shows an image **(subtle)** — swipe/cover.rs, 7ccef33
- [ ] Kept swipe images are dropped when the tab closes and when browsing data is cleared — swipe/mod.rs
- [ ] Swipe behaviour is the same in tabs and link previews — swipe/mod.rs, eca222c
- [ ] The shadow beside the sliding page during a swipe is darkened — swipe_shadow.rs, 360942b
- [ ] Zoom per host (⌘+ ⌘- ⌘0), applied on commit and to the host's other open tabs; a zoom equal to the default is forgotten; private windows neither read nor save **(subtle)** — w/site_zoom.rs, 3fde13f
- [ ] Copy Page URL / Copy as Markdown Link show a short notice at the top of the page; an older notice's timer does not hide a newer one **(subtle)** — w/copy_notice.rs
- [ ] Markdown link escapes `[ ] \ ( )` and uses the URL when the title is blank — w/copy_notice.rs
- [ ] Take Screenshot: area, visible area, whole page; copies PNG and saves it with a localized name to the download folder, with a notice — w/screenshot.rs
- [ ] Screenshot failure shows the notice with a warning icon — w/screenshot.rs, 02a470b
- [ ] Area selection shows a hint and is cancelled by Esc, by losing focus, or by a drag under 4 pt **(subtle)** — w/screenshot.rs, e338410
- [ ] While a page handles a right click, the right button is reported as held **(subtle)** — w/held_mouse_button.rs, a55f1f5
- [ ] Export as PDF asks for a location, with a default name from the page — pdf.rs, 43b67f1
- [ ] Responsive Design Mode is per tab: device, size, rotate, scale, iPhone UA, Done — w/responsive.rs
- [ ] Responsive: the page shrinks to fit without changing its devicePixelRatio; changing the UA reloads **(subtle)** — w/responsive.rs
- [ ] Responsive works with the Web Inspector docked: the inspector resizes a slot view, not the page **(subtle)** — w/inspector_slot.rs, w/responsive.rs, 6b45cdb
- [ ] A docked inspector stays within its half in Split View — w/inspector_slot.rs, f700986
- [ ] Loading a blocked port shows an error page and keeps the requested URL in the address bar **(subtle)** — webkit.rs, security.rs, e2c2e91
- [ ] Failed-load error pages are not added to history — w/mod.rs, 2d282ce
- [ ] Crashed page: shown tab, its Split partner and agent-operated tabs reload at once; others when next shown; more than 3 crashes in a minute shows an error page — w/tab_sleep.rs, 64d3613
- [ ] In dark appearance a restored or woken tab shows the new-tab background instead of flashing white until it draws **(subtle)** — w/tabs.rs, d892da6
- [ ] Picture in Picture: menu toggles the page's largest playing video; item checked while active and disabled without a video — w/picture_in_picture.rs, w/mod.rs
- [ ] Automatic PiP (setting) starts on leaving a playing tab and ends on return; not started if the user came back before the answer; one started by hand is not ended **(subtle)** — w/picture_in_picture.rs, 6e68b39

## 2. Sidebar: general

- [ ] ⌃⌘S or the toolbar button slides the sidebar out/in; visibility is saved per window — w/sidebar.rs, session.rs
- [ ] Drag the edge to resize (160–480 pt); below 110 pt it snaps to compact with an animation; width is saved **(subtle)** — w/sidebar.rs
- [ ] View > Compact Sidebar toggles compact, is checked while on, and shows a hidden sidebar — w/sidebar.rs, w/mod.rs
- [ ] Content that no longer fits is clipped/faded while narrowing, not reflowed — w/sidebar.rs
- [ ] Close button only on the hovered row; in compact, a badge at the icon's top left — w/tab_list.rs
- [ ] After closing a tab with the mouse, the row that slides under the still pointer shows its close button, so tabs can be closed in a row **(subtle)** — w/sidebar_hover.rs, 5632b5e
- [ ] Hover is recomputed on scroll, rearrange, menu close and key change, and never stays on a row the pointer left **(subtle)** — w/sidebar_hover.rs, a8c182a
- [ ] No hover when another window covers the pointer or the row is scrolled or clipped away **(subtle)** — ui/hover.rs
- [ ] Hover fill shows on the selected tab too; a button inside a row shows its own background as well — w/sidebar_hover.rs
- [ ] Rows that do nothing on click (one-space header, profile name) show no hover — w/sidebar_hover.rs
- [ ] Right-click on empty space or a gap: New Tab, New Folder…, New Space… — w/sidebar.rs
- [ ] New Tab row under each listed space's last row; clicking switches to that space first and opens there — w/new_tab_row.rs
- [ ] New Tab row: scrolls with the list, not counted by ⌘1–9 or next/previous, hidden when the space is collapsed or in compact — w/new_tab_row.rs
- [ ] New Tab row's tooltip and VoiceOver name include the space; right-click gives the empty-area menu for that space — w/new_tab_row.rs
- [ ] Private windows keep a New Tab row at the top of the sidebar — w/new_tab_row.rs
- [ ] Spacing after every row is decided afresh each time the list is arranged (stale gaps otherwise) **(subtle)** — w/tab_list.rs, 1f036d3
- [ ] Sidebar widgets exist but are switched off (`WIDGETS_ENABLED`); neither cards nor their settings appear — w/sidebar_widgets.rs, c42aae5

## 3. Sidebar: tabs

- [ ] A tab is selected on mouse down, not mouse up; dragging starts from the same press **(subtle)** — w/tab_list.rs, 3aec8f9
- [ ] Long titles fade at the end; the fade follows which controls (dot, audio, close, pin) are visible **(subtle)** — w/fading_title.rs
- [ ] The full title is in the tooltip — w/tab_list.rs
- [ ] A busy dot (blinking) shows when an agent operates the tab or replies in its conversation; hovering swaps it for the close button — w/tab_activity.rs
- [ ] Audio button on tabs playing sound; click mutes; stays while the tab is muted even when silent — w/tab_list.rs
- [ ] Page > Mute Tab ⇧⌘M; the title switches between Mute and Unmute — w/mod.rs
- [ ] Context menu: Reload, Duplicate, Copy URL, bookmark add/remove, mute; Split View, pin, folder, sleep; Close last — w/tab_menu.rs, 54e88b8
- [ ] Add/Remove Bookmark is missing in private windows — w/tab_menu.rs
- [ ] The menu of a sleeping or not yet loaded tab uses the saved URL and title **(subtle)** — w/tab_menu.rs, d0213d1
- [ ] The menu is built when opened; VoiceOver's Show Menu opens it too — w/tab_menu.rs, 448e206
- [ ] Duplicate Tab opens right after the original — w/tab_menu.rs
- [ ] Favicon follows a script that swaps the icon; only the latest request is used; reset on moving to a new host **(subtle)** — w/favicon.rs, ca08e48, e53a870
- [ ] Unloaded tabs show the saved site icon — favicon_cache.rs
- [ ] During back/forward the title comes from the history entry, not the previous page **(subtle)** — w/tabs.rs, a5afa26
- [ ] Links opened in new tabs go right after the current tab, several in the order opened **(subtle)** — w/tabs.rs
- [ ] ⌘-click and middle-click open in the background; with ⇧ in front — w/page_web_view.rs, f732bf2
- [ ] Closing the selected tab picks the next tab within the same space — w/tabs.rs
- [ ] Closing the last tab of a space shows a new tab page there; the window closes only when it has no tabs at all — w/tabs.rs, w/spaces.rs
- [ ] When the remembered tab of another space closes, its neighbour is remembered but not loaded **(subtle)** — w/spaces.rs, 3ec8e1d
- [ ] ⌘1–⌘8 pick the nth visible row, ⌘9 the last; collapsed tabs are not counted; ⇧⌘[ and ⇧⌘] follow the same order — w/sidebar_order.rs, menu.rs
- [ ] Pinned tabs sit at the top of the space and show a pin instead of close; clicking the pin unpins — w/tab_list.rs
- [ ] Pinned tabs still show the busy dot — w/tab_list.rs
- [ ] Tabs the agent opened hidden are not in the sidebar, switcher, palette, suggestions or ⌘1–9 — w/tabs.rs, chat/mod.rs
- [ ] A tab dragged to the end stays before hidden tabs; hidden tabs stay hidden when a space is deleted **(subtle)** — w/tab_drag.rs, w/spaces.rs, 6a3ebcc, 23e8d75
- [ ] Tab sleep: 5/15/30 min, 1/2/6 h or never; shown, Split, agent-operated, audible, capturing and PiP tabs are exempt — w/tab_sleep.rs
- [ ] The sleep clock starts when a tab stops being shown; switching panes in Split View counts as activity **(subtle)** — w/tab_sleep.rs, e48413f
- [ ] Put Tab to Sleep in the tab menu — w/tab_menu.rs
- [ ] A woken tab reloads with its history; its address appears when the page arrives — w/tab_sleep.rs, page_url.rs

## 4. Sidebar: folders, site groups, slide animation

- [ ] New Folder… creates a folder, which may be empty; the header click collapses; right-click renames or deletes — w/tab_groups.rs
- [ ] Deleting a folder keeps its tabs, outside it — w/tab_groups.rs
- [ ] The folder list of a space is shared by its windows — w/tab_groups.rs
- [ ] Tab menu: Move to Folder, Remove from Folder; pinned tabs cannot be in folders — w/tab_menu.rs, w/tab_groups.rs
- [ ] Activating a tab in a collapsed folder, group or space expands it, except the first activation after restoring the session **(subtle)** — w/tab_groups.rs, w/spaces.rs
- [ ] Site groups form at 3 tabs of one host (www. ignored), stay at 2, dissolve at 1 **(subtle)** — w/site_stacks.rs
- [ ] The group header sits at the first tab's position with favicon, name, count and tooltip — w/site_stacks.rs
- [ ] The group name is the title part matching the host, else a shared start or end, else the host; that part is removed from the tab titles unless that empties them **(subtle)** — w/site_stacks.rs, ca08e48
- [ ] Not grouped: pinned, in a folder, in a Split pair, private windows — w/site_stacks.rs
- [ ] Group menu: Move to New Folder, Never Group This Site, Close All — w/site_stacks.rs
- [ ] Group collapse is per window and not saved — w/site_stacks.rs
- [ ] Clicking a header slides its rows and turns the chevron; clicking again mid-way reverses from the current position **(subtle)** — w/list_motion.rs, 0e08f20
- [ ] The list is laid out in its final state at once; any other change, drag, swipe or resize mid-slide ends the animation cleanly **(subtle)** — w/list_motion.rs, 0e08f20
- [ ] The part that opens or closes fades with the amount shown — w/list_motion.rs, 1843c26
- [ ] The clicked header stays put on screen unless the list becomes too short **(subtle)** — w/list_motion.rs
- [ ] Only header clicks animate; restore, auto-expand and changes from other windows do not **(subtle)** — w/list_motion.rs

## 5. Tab, folder and space drag & drop

- [ ] A drag starts after 4 pt; an image of the row follows the pointer and other rows make room — w/tab_drag.rs, w/press_drag.rs
- [ ] The drop target is decided by the image's centre, not the pointer **(subtle)** — w/tab_drag.rs
- [ ] The list scrolls near its edges, also when the mouse is held still **(subtle)** — w/tab_drag.rs, w/press_drag.rs
- [ ] Dropping on the middle of another row makes a Split View pair (target left, dragged right) — w/tab_drag.rs
- [ ] Dropping on the left/right edge of the page pairs it with the tab shown before the drag; that half is highlighted **(subtle)** — w/tab_drag.rs
- [ ] Dragging one tab of a pair onto the other swaps sides; dragging it out ends Split View and moves it — w/tab_drag.rs, w/split_sidebar.rs
- [ ] Dropping on a folder header puts the tab first in it; a collapsed folder expands; dropping at the bottom moves the tab out — w/tab_drag.rs
- [ ] Pinned tabs move only among pinned tabs — w/tab_drag.rs
- [ ] Dropping on a New Tab row puts the tab at the end of that space — w/tab_drag.rs, w/new_tab_row.rs
- [ ] Tabs cannot be dragged to another space — w/tab_drag.rs
- [ ] A drag does not start a space swipe, and a slide in progress ends first — w/space_swipe.rs, w/list_motion.rs
- [ ] The new order is saved when the drag ends — w/tab_drag.rs, session.rs

## 6. Spaces: current space and views

- [ ] Each window has a current space; each space remembers its selected tab; both restored with the recent order — w/spaces.rs, 2f40db8
- [ ] Entering an empty space opens a new tab page, closed again if you leave without using it **(subtle)** — w/spaces.rs
- [ ] With no remembered tab, the first visible tab is shown, or the first in order if all are folded away **(subtle)** — w/spaces.rs, core/
- [ ] Bringing forward a tab of another space moves the current space; background and hidden agent tabs do not — w/spaces.rs
- [ ] A new window starts in the front window's current space — w/spaces.rs
- [ ] Deleting the current space moves to the next space of the profile, else the previous, else another profile — w/spaces.rs
- [ ] One-space view: name header, no chevron, no collapse; all-spaces view: collapsible headers, no other profile's spaces — w/spaces.rs
- [ ] The view is stored per profile; Show All Spaces is checked when on and disabled with one space — w/spaces.rs, menu.rs
- [ ] An all-spaces profile with a single space behaves like the one-space view and ignores a saved collapse **(subtle)** — w/spaces.rs, b4d69b8
- [ ] Collapsing a space changes neither the current space, the page nor the focus **(subtle)** — w/spaces.rs
- [ ] Compact: headers show the first grapheme of the name with the mark, and still collapse on click — w/spaces.rs
- [ ] Header menu: New Tab, Run Recipe, Edit Space…, Show Working Folder, Move Up, Move Down, Delete Space… — w/spaces.rs, 54e88b8
- [ ] Header shows terminal running/attention dots with space reserved so the name does not shift **(subtle)** — w/spaces.rs
- [ ] The list keeps its scroll position per space (per profile in the all-spaces view) while the window is open **(subtle)** — w/space_swipe.rs, ef29d47
- [ ] Space menu: list with profile headers and a check; Previous/Next ⌃⌘[ ⌃⌘] stop and are disabled at the ends — menu.rs, w/space_switch.rs
- [ ] Stepping into an all-spaces profile lands on its last used space — w/space_switch.rs, b6f18be
- [ ] Switching by dot, menu or key slides the list a little in that direction — w/space_switch.rs

## 7. Space dots, swipe and reorder

- [ ] One dot per space; a profile in the all-spaces view is one dot; a single dot is not shown — w/space_strip.rs
- [ ] Dots shrink, then the row scrolls, when they do not fit; current and marked dots keep full size — w/space_strip.rs, w/space_dot.rs
- [ ] The row scrolls to the current dot only when the space or width changes, not while the user scrolls it **(subtle)** — w/space_strip.rs
- [ ] "+" is fixed at the right; its context menu and the row's give New Space… and Show All Spaces — w/space_strip.rs
- [ ] Clicking the current space's dot in the all-spaces view scrolls to its header — w/space_strip.rs
- [ ] Marks by priority: needs attention, working (blinks), unread notification (ring); a profile's dot shows the strongest — w/space_strip.rs
- [ ] Unread clears only when the space is shown in a front window with the app active; not kept across launches **(subtle)** — w/space_strip.rs
- [ ] Agent attention stays until the confirmation is answered, declined or the conversation ends — w/space_strip.rs, chat/mod.rs
- [ ] Dot tooltip/VoiceOver name includes the space or profile and its mark; the current one is selected — w/space_dot.rs
- [ ] Dot menu adds New Space…, Show All Spaces and a Profile submenu; Delete Space… is last — w/space_strip.rs
- [ ] With several profiles, a line above the dots names the current profile (menu on right-click, nothing on click); hidden in compact and private — w/space_strip.rs
- [ ] Two-finger swipe over the list moves it with the fingers, the neighbour's list beside it at its scroll position with its future tab highlighted **(subtle)** — w/space_swipe.rs
- [ ] A gesture is a swipe only if it starts more sideways than vertical and keeps that role; events are held until the direction is known **(subtle)** — w/space_swipe.rs, core/, 28b44d7
- [ ] It switches at most one space, past 30 % of the width or a fast flick; momentum and mouse wheels are ignored **(subtle)** — w/space_swipe.rs, core/
- [ ] Toward a side with no space the list does not move at all — w/space_swipe.rs, 2a00941
- [ ] Page, current space and dot change only once the swipe is decided **(subtle)** — w/space_swipe.rs
- [ ] The settle animation starts where the list was drawn (it flashed back for one frame) **(subtle)** — w/space_swipe.rs, d1a3160
- [ ] Another switch, a deletion, closing or resizing during a swipe puts the list back — w/space_swipe.rs
- [ ] The swipe also works in compact, not in private windows or during a tab drag — w/space_swipe.rs
- [ ] Reorder by dragging a dot or an all-spaces header, within the profile only, with a line at the target — w/space_order.rs, 2cae9a8
- [ ] A press under 4 pt is a click; ⌃-press opens the menu instead of dragging **(subtle)** — w/press_drag.rs
- [ ] Esc, or releasing over 40 pt away, cancels; the image fades while a release would cancel **(subtle)** — w/press_drag.rs, w/space_order.rs
- [ ] The drag is cancelled if the profile's spaces change meanwhile (other window, agent) **(subtle)** — w/space_order.rs
- [ ] Move Up/Move Down in the menus, disabled at the ends — w/space_order.rs, menu.rs
- [ ] The new order appears in every window, menu, shortcut, swipe and space list; current space, scroll and collapse stay — w/space_order.rs

## 8. Space and profile sheets

- [ ] New/Edit Space: name, key, profile, agent in new tabs (Default names what the setting does) — w/spaces.rs
- [ ] The key follows the name until edited, gets -2… when taken, fits the length limit, and stays empty for non-ASCII names **(subtle)** — w/spaces.rs, space.rs, e53a870
- [ ] Key errors show live in red (characters, leading dash, length, taken, folder exists) and disable the confirm button — w/spaces.rs
- [ ] The sheet is laid out again when an error note appears — w/spaces.rs
- [ ] Choosing New Profile shows its name and key fields; changing the profile recomputes the suggested key **(subtle)** — w/spaces.rs, user_profile.rs
- [ ] Popups keep entries whose titles are equal (spaces with the same name) and map to the right one **(subtle)** — w/spaces.rs, 54ea16c
- [ ] Editor state is per sheet, so sheets in two windows do not mix **(subtle)** — w/spaces.rs, e53a870
- [ ] Esc and Return reach the buttons from any field — w/spaces.rs, aa0d70d
- [ ] A failed key change shows an alert after the sheet closes; the folder is moved back and the key kept — w/spaces.rs, space.rs
- [ ] "?" beside the key explains it by tooltip and popover — ui/help_button.rs, 97a5e01
- [ ] Delete Space/Profile lists what goes, Cancel is default; the last profile cannot be deleted — w/spaces.rs
- [ ] Show Working Folder creates the folder first; an alert appears if that fails — w/spaces.rs
- [ ] With several profiles, every list of spaces adds the profile name — space.rs
- [ ] Profile appears only in the Space menu and New Space sheet while there is one — w/spaces.rs

## 9. Address bar

- [ ] A click selects all, on mouse up; a drag selection is kept **(subtle)** — w/address_bar.rs, 42136fc
- [ ] Merely selecting or focusing the field never reloads the page **(subtle)** — w/address_bar.rs, b527345
- [ ] Only Return acts; losing focus never commits (it closed settings) **(subtle)** — w/address_bar.rs, 3e2aed1
- [ ] After Return, focus moves to the page only once the key is handled, or the page's autofocused form is submitted by it **(subtle)** — w/address_bar.rs, 2d282ce
- [ ] ⌘Return/⌘Enter opens in a background tab after the current one; ⌘⇧Return in front — w/address_bar.rs, 99546a8
- [ ] After ⌘Return the bar shows the page's address and focus returns to the page; on a new tab page the bar stays focused and empty **(subtle)** — w/address_bar.rs, 99546a8
- [ ] Return variants do nothing while an input method composes or the field is empty **(subtle)** — w/address_bar.rs, d58a6ec
- [ ] Esc closes suggestions and restores the page's address, selected; the first Esc only cancels composition **(subtle)** — w/address_bar.rs
- [ ] Tab accepts a completion if one is shown, otherwise leaves the field — w/address_bar.rs, e53a870
- [ ] When editing ends without opening anything, the page's address is put back, after any click on a suggestion was handled **(subtle)** — w/address_bar.rs, c9aee7a
- [ ] Page navigation does not replace text being edited; switching tabs does **(subtle)** — w/address_bar.rs
- [ ] An overlong host is cut at its start; editing, copying and VoiceOver get the full address **(subtle)** — w/address_bar.rs, f3e5cb0
- [ ] The full address returns when editing begins on a shortened one — w/address_bar.rs
- [ ] The address shown is the committed page's; a load the user starts shows at once, a load the page starts only on arrival **(subtle)** — page_url.rs
- [ ] A blank tab Noctis opened shows an empty bar; a blank page opened by a page shows about:blank — page_url.rs
- [ ] Displayed addresses and titles are cut at 2,048 characters; editing and copying are not — ui.rs
- [ ] Input rules: URL opens, else searches; emails and numbers such as 3.14 are searched; local hosts open over http — core/, 56b5f87
- [ ] `noctis://settings/…` opens settings and `noctis://downloads` the downloads page, also from the palette and new tab page — w/address_bar.rs, 981e1ec
- [ ] Placeholder differs in private windows — w/address_bar.rs
- [ ] Page icons (lock, key, translate, shield, pop-ups, star) are hidden while settings are shown — w/address_bar.rs
- [ ] Star toggles the bookmark and reflects the page — w/bookmarks.rs
- [ ] Key button appears with a password field, including fields added later and pages restored from the back/forward cache; opens Passwords **(subtle)** — w/passwords.rs, ac2f0ae
- [ ] Translate button only on pages in another language, sampled again after 1, 2 and 4 s; always while translating or translated **(subtle)** — w/page_language.rs, e6965cb
- [ ] Shield only when an ad was blocked or blocking is off here; back/forward keeps the page's earlier state **(subtle)** — w/ad_blocks.rs, d3de5b0
- [ ] Shield toggles blocking for the domain and reloads its tabs — w/ad_blocks.rs, content_blocker.rs
- [ ] Pop-up button lists blocked windows (up to 5) and Always Allow; the latter not in private windows — w/popups.rs
- [ ] A pop-up opened within 5 s of a click or key press is allowed — w/user_activity.rs, 88e3715
- [ ] Add to Noctis button on Chrome Web Store extension pages — w/extension_store.rs

## 10. Address suggestions

- [ ] Sources: open tabs (max 3), bookmarks, history, search (max 4), 8 in all — w/address_suggestions.rs, suggestions.rs
- [ ] ↑↓ put the row's address in the field; going past the end restores the typed text **(subtle)** — w/address_suggestions.rs
- [ ] An open-tab row switches to that tab in any window of the same kind — w/address_suggestions.rs
- [ ] Inline completion only when typing forward at the end; ⌫ removes it, → or ⇥ accepts **(subtle)** — w/address_bar.rs
- [ ] A host typed in full is never completed to a longer one **(subtle)** — suggestions.rs, c9aee7a
- [ ] The list never becomes key, and the first click works in an inactive window **(subtle)** — w/address_suggestions.rs
- [ ] Late search-engine replies for older input are dropped **(subtle)** — w/address_suggestions.rs
- [ ] Search suggestions are opt-in, never private, never for addresses or text containing a URL — suggestions.rs

## 11. Command palette and tab switcher

- [ ] ⌘K opens it over the window; it closes on Esc or when it stops being key — w/palette.rs
- [ ] Prefixes `:` `@` `#` `/` `>` limit the scope; the icon shows which — w/palette.rs
- [ ] With only a prefix it lists all actions or tabs, first bookmarks, or recent history — w/palette.rs
- [ ] Menu actions are collected on opening, validated against the browser window and shown with their menu path **(subtle)** — w/palette.rs
- [ ] Tabs from all windows and spaces of the same kind (normal or private) — w/palette.rs
- [ ] ↩ new tab, ⇧↩ this tab, ⌥↩ Split View, ⌘↩ preview; the same with clicks; hint shown only for page results — w/palette.rs
- [ ] Search and Ask rows stay reachable at the end of the list — w/palette.rs
- [ ] `>` runs a command in a new terminal; not in private windows or with the terminal off — w/palette.rs, w/terminals.rs
- [ ] The top edge stays fixed as the list grows or shrinks — w/palette.rs
- [ ] ⌘W and similar do not act on the window behind it **(subtle)** — w/palette.rs, menu.rs
- [ ] Highlighted row and mouse selection always agree **(subtle)** — w/palette.rs, e53a870
- [ ] ⌃⇥/⌃⇧⇥: most-recent order, list shown while ⌃ is held, release switches, Esc cancels, quick press toggles — w/tab_switcher.rs
- [ ] The switcher leaves ⌃⇥ to a focused terminal **(subtle)** — w/tab_switcher.rs, ca2ce80
- [ ] The switcher scrolls past 12 rows and copes with a tab closing meanwhile — w/tab_switcher.rs

## 12. New tab page

- [ ] Shown for empty tabs and at launch with nothing to restore — w/new_tab_page.rs
- [ ] On ⌘T the address bar gets focus, not the page's search field **(subtle)** — w/new_tab_page.rs
- [ ] The search field accepts URLs and names the search engine — w/new_tab_page.rs
- [ ] Up to 10 shortcuts per space with add/edit/delete; an edit is dropped if the list changed meanwhile **(subtle)** — shortcuts.rs, w/new_tab_page.rs, e53a870
- [ ] Icon from the site's touch icon, then favicon, then a globe; fetched again when the URL changes — shortcuts.rs
- [ ] Up to 3 recently closed tabs of the space and window with the time; choosing one replaces the empty tab, except in Split View **(subtle)** — w/new_tab_page.rs
- [ ] Changes show in every open new tab page — w/new_tab_page.rs
- [ ] Columns reduce with width; it scrolls when too tall; in Split View it covers only its own side — w/new_tab_page.rs
- [ ] Laid out again at the final size after the agent column animates **(subtle)** — w/chat_column.rs, w/new_tab_page.rs
- [ ] Private windows show only the search field — w/new_tab_page.rs
- [ ] Setting (global, per-space override) opens the agent column with every new tab, not for restored or hidden tabs — w/chat_column.rs, space.rs

## 13. Find bar

- [ ] ⌘F shows the bar and selects its text; searches on each keystroke from the top — w/find.rs, w/mod.rs
- [ ] Return next, ⇧Return previous; ⌘G and ⇧⌘G — find_bar.rs, menu.rs
- [ ] Count "n / m" or "Not found"; at least 1 when WebKit found a match the count missed **(subtle)** — w/find.rs
- [ ] "Not found" is localized in all 10 languages (the AppKit bar has it in code as English) — find_bar.rs
- [ ] Results of older searches are dropped so index and selection stay in step **(subtle)** — w/find.rs, e2c2e91
- [ ] Match Case toggles and searches again — w/find.rs, 40d4f43
- [ ] ⌘E uses the selection in a text field or the page and opens the bar — w/find.rs
- [ ] Esc or × closes and returns focus to the page; switching tabs closes it — w/find.rs
- [ ] The bar keeps clear of the agent column — w/layout.rs

## 14. Link status

- [ ] Hovered link's URL at the page's bottom left, active tab only, gone on tab switch — link_status.rs
- [ ] No user info; non-ASCII path decoded; host as is — link_status.rs
- [ ] At most 60 % of the width; the host is cut from its start, never the registrable domain **(subtle)** — link_status.rs

## 15. Link preview (Peek)

- [ ] Opens by ⇧-click, Preview Link, ⌘↩ in the palette, and ⌘-click in the terminal — w/peek.rs, dfcc992
- [ ] Click outside, × or Esc closes; ⌘W closes it before the tab — w/peek.rs, menu.rs
- [ ] Esc is left to the address bar, find field or an input method when they have it **(subtle)** — w/peek.rs, 318459d
- [ ] Open in Tab keeps the page and its history; before the first commit it loads the address it was opened with **(subtle)** — w/peek.rs, bda9004
- [ ] The header follows the page's committed address — w/peek.rs, e53a870
- [ ] Downloads, HTTPS warnings and allowed new windows go to a tab — w/peek.rs
- [ ] A link that is not http(s) only closes the preview — w/peek.rs

## 16. Split View

- [ ] ⌃⌘V opens a new tab on the right, again to end; Split View with Current Tab in the tab menu — w/split.rs, w/tab_menu.rs
- [ ] Only tabs of the same space pair up — w/split.rs, 1e5efa8
- [ ] The pair is stacked in the sidebar as one group; the right tab follows the left tab's folder — w/split_sidebar.rs
- [ ] Divider: minimum 200 pt, snaps near 50:50, double-click resets — w/split.rs
- [ ] After a double-click the drag is ignored until mouse up, and moves under 3 pt are not drags **(subtle)** — w/split.rs, 03f52cb
- [ ] A click in a pane or reaching it by key makes it active; page scripts cannot **(subtle)** — w/split.rs, bc28420
- [ ] Two address capsules placed as if 50:50, each with back, forward, reload; toolbar ones are hidden — w/split_address.rs
- [ ] Clicking the other capsule switches on the first click, also in an inactive window, and does not drag the window **(subtle)** — w/split_address.rs
- [ ] Text being edited is discarded before the active side changes **(subtle)** — w/split_address.rs, 8e3ceea
- [ ] The agent column follows the left tab — w/chat_column.rs
- [ ] New tab page and reader cover only the pane they belong to — w/layout.rs
- [ ] Pair and ratio persist; a pair with one unsaved side is dropped — session.rs
- [ ] A dialog held by the partner appears when it is joined — prompts.rs

## 17. Downloads

- [ ] Toolbar button appears while downloads run and for an hour after; it hides itself on time **(subtle)** — w/downloads_button.rs, 54749bd
- [ ] Ring shows overall progress; popover lists the 5 latest with stop, pause, resume, retry, Finder, Show All — w/downloads_button.rs
- [ ] Downloads page (⌥⌘L): grouped by day, search, open file, source page, Finder, remove, Clear All — w/downloads_page.rs
- [ ] ⌥⌘L goes to an already open downloads tab of the space — w/downloads_page.rs
- [ ] Files gone from disk are marked deleted; the list is capped at 1,000 — downloads.rs
- [ ] Names in use get a number; a paused file's name stays reserved — downloads.rs
- [ ] Ask-where shows a save sheet on the window; a download waiting for it is not counted as running **(subtle)** — downloads.rs
- [ ] Replacing a file writes to a temporary name and renames at the end **(subtle)** — downloads.rs, 56b5f87
- [ ] Resume pressed before the resume data has arrived waits for it **(subtle)** — downloads.rs
- [ ] A network cut retries by itself up to 3 times with growing delay — downloads.rs
- [ ] Quitting asks, then pauses (waits at most 3 s); next launch lists them as paused — downloads.rs, app.rs
- [ ] Private downloads are listed only in private windows; closing the last one asks, stops them and deletes partial files — downloads.rs, a231501
- [ ] The Dock's Downloads stack bounces when a download finishes — downloads.rs

## 18. Settings: frame

- [ ] ⌘, opens settings inside the window: categories over the sidebar, content over the page; toolbar stays — w/settings_window.rs
- [ ] Closes with Esc, ×, ⌘W, a tab switch or opening an address; focus goes back — w/settings_window.rs, w/focus_return.rs
- [ ] The address bar shows `noctis://settings/<pane>`; a `#section` scrolls there; unknown opens General — w/settings_window.rs
- [ ] The last pane is remembered; the category column takes the sidebar's width at opening, but stays wide enough for names if that is compact or hidden — w/settings_window.rs
- [ ] The scroll position is kept when a pane refreshes **(subtle)** — w/settings_window.rs
- [ ] Search covers names, descriptions, "?" text, headings and choices; results grouped by category — w/settings_search.rs
- [ ] Show, or Return in the field, opens the first result, scrolls and highlights it; not Return that confirms IME text **(subtle)** — w/settings_search.rs, 6d75f08
- [ ] Row actions (edit, delete, move) appear on hover or focus but are only transparent, so keyboard and VoiceOver reach them **(subtle)** — ui/reveal.rs
- [ ] "?" shows the text as tooltip and popover; Esc closes only the popover **(subtle)** — ui/help_button.rs
- [ ] Popups widen to their longest choice — w/settings.rs, d68af85
- [ ] A pane that is shown is rebuilt when its data changes elsewhere — w/settings.rs
- [ ] An edit or delete re-checks its item if the list changed while the sheet was open **(subtle)** — w/agent_prompt_settings.rs, w/recipe_settings.rs, e53a870
- [ ] Text editors: Return new line, ⌘Return saves, Tab next field — ui/multiline_field.rs, 768a110

## 19. Settings: panes

- [ ] General: Default browser (Make Default…, or states it is), Language with Restart when changed — w/settings_panes.rs, i18n.rs
- [ ] General: Close windows with ⇧⌘W, Tour (Show Tour…) — w/settings_panes.rs
- [ ] Appearance: Theme (Sidebar Widgets section off) — w/settings_panes.rs
- [ ] Tabs: sleep delay, group same-site tabs, sites never grouped (restore, Clear All), open the agent in new tabs — w/settings_panes.rs, w/site_stacks.rs
- [ ] Browsing > Search: engine, search suggestions — w/settings_panes.rs
- [ ] Browsing > Downloads: folder, ask each time — w/settings_panes.rs
- [ ] Browsing > Translation: engine, model (only for agents) — w/settings_panes.rs
- [ ] Browsing > Page Zoom: default, per-site list with Reset; Video: automatic PiP — w/site_zoom.rs, w/settings_panes.rs
- [ ] Terminal: Use terminal; theme, Ghostty theme, font, size, scrollback; Option as Meta, notify, keep awake; restore content — w/terminal_settings_rows.rs
- [ ] Values left at "Ghostty config" keep the config file's; changes apply to open terminals at once — w/terminal_settings_rows.rs, terminal_settings.rs
- [ ] Agent > Safety: actions to confirm — w/settings_panes.rs
- [ ] Agent > External Agents: allow connections, default space, space per project with Copy — w/agent_client_settings.rs
- [ ] External agent clients: Register… with confirmation; "…" gives Show Added Content, Show in Finder, Unregister; Register Again if another copy is registered — w/agent_client_settings.rs
- [ ] Client registration failure shows what to add by hand with Copy — w/agent_client_settings.rs
- [ ] Approved programs listed per space with Revoke… — w/agent_client_settings.rs
- [ ] Quick prompts: add, edit, delete, drag by grip or move up/down — w/agent_prompt_settings.rs
- [ ] Recipes: add, edit, run, delete; weekday/time fields enabled only for schedules that use them — w/recipe_settings.rs
- [ ] A recipe deleted while its sheet is open is not brought back by Save **(subtle)** — w/recipe_settings.rs, 096fac7
- [ ] Changing a schedule does not run the recipe right away **(subtle)** — w/recipe_settings.rs, w/recipes.rs
- [ ] Privacy: block ads, reject cookie consent, HTTPS only — w/settings_panes.rs, w/cookie_consent.rs
- [ ] Privacy: sites not blocked with Block Again (profile named when several) — w/settings_panes.rs
- [ ] Privacy: filter lists last update, Update Now, Details per list — w/settings_panes.rs, content_filters.rs
- [ ] Privacy: Clear browsing data… opens the dialog — site_data.rs
- [ ] Site Permissions: defaults for other sites; table per space with a popup per kind — site_permissions_window.rs
- [ ] Permission table sorts by site and last used (newest first; sites without a record are oldest); Remove needs a selection — site_permissions_window.rs
- [ ] Right-clicking an unselected row acts on that row, a selected one on the whole selection **(subtle)** — site_permissions_window.rs
- [ ] The table updates when a prompt elsewhere records a decision — site_permissions_window.rs
- [ ] Allowing notifications for a site also asks for macOS permission **(subtle)** — site_permissions_window.rs

## 20. Site info, permissions and page prompts

- [ ] Lock states: secure, not secure, mixed content, certificate exception — security.rs
- [ ] The sheet shows the certificate and Ask/Allow/Don't Allow popups that apply at once; none in private windows — w/site_info.rs
- [ ] The sheet keeps changing the site it was opened for even if the tab moves on **(subtle)** — w/site_info.rs, e53a870
- [ ] Permission sheets: Return does nothing, Esc denies, focus never starts on Allow **(subtle)** — ui.rs (no_default_button), prompts.rs
- [ ] Certificate exception sheet names the failed host; Cancel is default — prompts.rs, security.rs
- [ ] Alert, confirm and prompt are sheets titled with the calling frame's host — prompts.rs
- [ ] Alerts, confirms, prompts and logins (not file choosers) from a tab not on screen wait until it is shown; cancelled if it closes or moves on **(subtle)** — prompts.rs
- [ ] From the second dialog on, "Stop dialogs from this page"; reset when the page changes — prompts.rs
- [ ] HTTP login focuses the user name (or password if the name is known) and says when the last try was wrong — prompts.rs
- [ ] Esc works on every sheet in every language (AppKit only knows the English "Cancel") **(subtle)** — ui.rs
- [ ] Irreversible confirmations have Cancel as default and a destructive button — ui.rs (cancel_by_default)
- [ ] Buttons that need text stay disabled while the field is blank — ui.rs (enable_when_filled)
- [ ] While a sheet is up, menu items and shortcuts except editing and Quit do nothing to the window behind **(subtle)** — sheet_gate.rs
- [ ] HTTPS-only warning page with Continue with HTTP; reload and back try https again — https_only.rs
- [ ] A form that could not be sent over HTTPS says so — https_only.rs

## 21. Agent column

- [ ] ⌃⌘A or the toolbar button slides it; width 280–640 pt by dragging, saved per window — w/chat_column.rs
- [ ] Open state and conversation are per tab; switching tabs shows them without animation **(subtle)** — w/chat_column.rs, 0811c77
- [ ] Opening focuses the input; closing returns the focus — w/chat_column.rs, w/focus_return.rs
- [ ] Picker lists conversations of all spaces grouped by space, agent and model in the subtitle — chat/mod.rs
- [ ] New Agent menu: per space (current first) Claude Code, Antigravity, Connect from External Agent… — chat/mod.rs
- [ ] "…": model, thinking effort, delegate to Haiku (Claude Code), don't confirm, make recipe, clear, delete — chat/mod.rs
- [ ] For an external conversation "…" offers the connection command and MCP JSON; its input is read-only — chat/mod.rs
- [ ] Return sends, ⇧Return or ⌥Return new line, Tab moves focus, ⌥Tab types a tab; none while composing **(subtle)** — chat/mod.rs
- [ ] The send button becomes Stop while replying — chat/mod.rs
- [ ] Sending without a conversation starts a Claude Code one in the window's space — chat/mod.rs
- [ ] Attach tabs of the space; chips detach on click; closed tabs drop out; attachments clear on switching conversation **(subtle)** — chat/mod.rs
- [ ] Quick prompt buttons and gear while the conversation is empty; not for external agents or private windows — chat/mod.rs
- [ ] A comparing prompt uses the Split partner, else a menu to choose; ignored if the active tab changed meanwhile **(subtle)** — chat/mod.rs
- [ ] A prompt sent while a reply runs is left in the input instead **(subtle)** — chat/mod.rs
- [ ] Links in the conversation open in a new tab of the conversation's space — chat/mod.rs
- [ ] Eye button lists hidden tabs only while there are any; choosing one moves it to the sidebar and selects it — chat/mod.rs
- [ ] The conversation view reloads and redraws if its web process ends **(subtle)** — chat/mod.rs, add5dd4
- [ ] Deleting the shown conversation clears the column in every window — chat/mod.rs, 9d3287a
- [ ] A conversation needing approval is brought into view (its tab, or a window of its space) only if no window shows it **(subtle)** — chat/mod.rs (reveal)
- [ ] Clicking or typing in a tab the agent operates stops the agent, with a notice — agent/, chat/mod.rs
- [ ] Writing Tools only from the context menu, no floating button over the input — chat/mod.rs
- [ ] The column gets shorter at once when the terminal opens — w/layout.rs, dd6e2ee
- [ ] Menu items name the agent the request goes to and are renamed each time a menu opens **(subtle)** — w/mod.rs, 1b1a5b5

## 22. Confirmations (card, bar, notifications)

- [ ] Card buttons are reachable by Tab, with Return or Space; cards never take focus — chat/mod.rs
- [ ] Cards for hidden tabs have Show Tab — chat/mod.rs
- [ ] The answered card stays, saying allowed once, allowed on site, or not allowed — chat/mod.rs
- [ ] The bar at the top of the page shows the oldest confirmation for the active tab only — w/approval_bar.rs
- [ ] Bar buttons ignore clicks for 0.6 s after a new confirmation appears **(subtle)** — w/approval_bar.rs, 5d3d0e8
- [ ] The bar wraps to 3 lines; if the text is cut off, Allow is replaced by Read in Agent Column, rechecked on resize **(subtle)** — w/approval_bar.rs
- [ ] Unanswered after 45 s counts as refused; in recipe conversations it notifies and waits an hour — agent/, w/recipes.rs, a0a2e7b
- [ ] First connection of an external agent asks which space to use; also offers a space for agents — agent/space_offer.rs

## 23. Explain, reader, translation

- [ ] Explain Selection Here shows a popover under the selection, clamped to the view and correct at any zoom **(subtle)** — w/inline_explain.rs
- [ ] Without Apple Intelligence it says why and offers Continue with Agent; result released on close — w/inline_explain.rs, assistant.rs
- [ ] Reader ⇧⌘R overlays the article, checked in the menu; says so when there is no article — w/reader.rs, reader/mod.rs
- [ ] Reader closes when another page commits or the URL changes, but not for a fragment **(subtle)** — w/reader.rs
- [ ] A late extraction is ignored if the page has moved on **(subtle)** — w/reader.rs, e53a870
- [ ] Reader links open in the tab, with ⌘ in a new tab; header has Save and Close — reader/mod.rs
- [ ] Reader sets the article's own language or none, not the UI language — reader/mod.rs
- [ ] Save as Markdown writes to `clips/` with -2, -3 on a clash; the alert offers Show in Finder; not in private windows — reader/mod.rs, w/reader.rs
- [ ] Translate/Show Original toggles; results appear piece by piece — w/translation.rs
- [ ] Translate Alongside Original only while not translated — w/translation.rs, w/mod.rs
- [ ] A translated tab keeps translating pages it moves to, including pushState (1 s wait), not fragment changes **(subtle)** — w/translation.rs, 35708d8
- [ ] Automatic runs skip silently; only runs the user started show alerts **(subtle)** — w/translation.rs
- [ ] A skipped page still counts as translated for the button and menu **(subtle)** — w/translation.rs
- [ ] Failure or Show Original restores the text and stops following — w/translation.rs
- [ ] Results for a page that changed mid-run are discarded — w/translation.rs
- [ ] Missing language data gives an alert naming the languages to download — w/translation.rs
- [ ] Private windows always use on-device translation — w/translation.rs

## 24. Terminal

- [ ] ⌃` toggles the current space's terminal, starting one if there is none; ⌃⌥` adds one — w/terminals.rs, menu.rs
- [ ] Terminals belong to the space and window; tabs do not affect them; shells of other spaces keep running — w/terminals.rs, 3fe031c
- [ ] Selected terminal and open state are kept per space, also across launches — w/terminals.rs, 769d582
- [ ] The shell is not resized during the slide, and is started before it **(subtle)** — w/terminals.rs, 65a53f5
- [ ] The backdrop is pinned by constraints; autoresizing through zero height made it vanish **(subtle)** — w/terminals.rs, ad3844a
- [ ] Height is dragged, at least 80 pt and leaving 120 pt for the page; saved per window — w/terminals.rs, w/layout.rs
- [ ] Strip: "+", hover ×, title from shell, else folder, else numbered space name; tooltip is the folder — w/terminal_strip.rs, 9e6646a
- [ ] Switching by a strip item is deferred until mouse handling ends, since it rebuilds the strip **(subtle)** — w/terminal_strip.rs
- [ ] IME: only committed text is sent; composition editing and candidate window stay with the IME **(subtle)** — terminal.rs
- [ ] Dictation and other text input outside a key press is accepted **(subtle)** — terminal.rs
- [ ] ⌘C and ⌘V work; ⌃⇥ goes to the program — terminal.rs, ca2ce80
- [ ] ⌘-click: web link previews, ⌘⇧ new tab; an existing path shows in Finder, also with `:line:col` — terminal.rs, 3f19110
- [ ] Risky paste asks, showing start, amount left and end; Cancel default — terminal.rs, a7c3a0a
- [ ] A program reading the clipboard asks; Don't Allow default — terminal.rs, a7c3a0a
- [ ] Closing with a running program asks (terminal, window, quit, turning the terminal off); idle shells do not — w/terminal_close.rs, f0f77f2
- [ ] The terminal confirmed is the one closed even if the strip changed meanwhile **(subtle)** — w/terminal_close.rs, e53a870
- [ ] `exit` closes the terminal; the last one closes the panel — w/terminals.rs
- [ ] Running dot from progress reports; treated as idle after 15 s without one **(subtle)** — terminal.rs
- [ ] Blue mark for finished, bell, notification or progress end while not watched; clears when watched — w/terminal_attention.rs
- [ ] ⌃⌘J goes to the next marked terminal across windows; disabled when there is none — w/terminal_attention.rs
- [ ] Notification for commands of 10 s or more while not watched, with exit code; click goes to it — w/terminal_notify.rs
- [ ] Restored terminals come back unstarted; the shell starts when shown, with the old text above a separator **(subtle)** — terminal_restore.rs
- [ ] Recently Closed Terminals keeps 10, including those of a closed window or a turned-off terminal — terminal_restore.rs, 93c09c2, 646f8f1
- [ ] Use terminal off hides every menu item, shortcut and strip — menu.rs, w/terminals.rs
- [ ] No terminal in private windows — w/terminals.rs

## 25. Extensions

- [ ] Puzzle button appears only with extensions enabled; pinned ones have their own buttons and badges — w/extension_toolbar.rs
- [ ] The puzzle is filled when one asks for the current site; its menu allows it there — w/extension_toolbar.rs
- [ ] The Allow item acts on the site shown when the menu opened **(subtle)** — w/extension_toolbar.rs
- [ ] Popup anchors to its button, or to the window's top centre when that is not visible **(subtle)** — w/extension_toolbar.rs
- [ ] Toolbar refresh is deferred so the button that sent the action is not destroyed in it **(subtle)** — w/extension_toolbar.rs
- [ ] Extensions menu in the menu bar; says when none are on — menu.rs, w/extension_toolbar.rs
- [ ] Add from Chrome Web Store, file or folder, Safari extensions of installed apps — w/extension_settings.rs
- [ ] Install sheet lists sites, permissions and unsupported ones; Return does nothing — extensions/install.rs
- [ ] Row: enabled (or profiles sheet), private windows, show in toolbar, options, site access, Remove… — w/extension_settings.rs
- [ ] Update wanting more access is held with Review…: Allow and Update, or Keep Current Version — extensions/mod.rs, w/extension_settings.rs
- [ ] Options open in a tab of the current space, or an alert if off there — w/extension_settings.rs
- [ ] Extension context menu items at the end of the page menu — w/context_menu.rs
- [ ] Permission requests while running are a sheet; Esc denies — w/extension_bridge.rs

## 26. Tour

- [ ] First launch shows the tour instead of the window; not to people with a saved session — tour/mod.rs
- [ ] Steps: welcome, import, appearance with live preview, agents and terminal, done — tour/pages.rs, tour/preview.rs
- [ ] Every choice is saved at once; Esc or Skip ends it from anywhere — tour/mod.rs
- [ ] The browser window opens before the tour window is gone, or the app would quit **(subtle)** — tour/mod.rs
- [ ] New-tab and new-window actions are disabled during the first-launch tour — tour/mod.rs
- [ ] New users get the terminal off unless they turn it on here **(subtle)** — tour/mod.rs
- [ ] Agent detection runs in the background ("Checking…") — tour/mod.rs
- [ ] Import needing Full Disk Access offers System Settings; asks the profile if there are several — tour/pages.rs
- [ ] Always dark; the preview follows the chosen theme — tour/preview.rs
- [ ] Help > Show Tour… brings an open tour forward; ⌘W ends it — tour/mod.rs, menu.rs

## 27. Menus & shortcuts

- [ ] App: About, Settings ⌘,, Site Permissions…, Hide ⌘H, Hide Others ⌥⌘H, Show All, Quit ⌘Q — menu.rs
- [ ] File: New Tab ⌘T, New Window ⌘N, New Private Window ⇧⌘N, Open Location ⌘L, Close Tab ⌘W, Close Window ⇧⌘W, Import… — menu.rs
- [ ] Turning off the ⇧⌘W setting removes the shortcut but keeps the item — menu.rs
- [ ] Edit: standard items, Copy Page URL ⇧⌘C, Copy as Markdown Link ⌥⇧⌘C, Open Passwords App, Find submenu (⌘F ⌘G ⇧⌘G ⌘E) — menu.rs
- [ ] View: Sidebar ⌃⌘S, Compact, Show All Spaces, Agent ⌃⌘A, Palette ⌘K, Split ⌃⌘V, Exit Split, zoom, Downloads ⌥⌘L — menu.rs
- [ ] Page: Reload ⌘R, Without Cache ⌥⇧⌘R, Reader ⇧⌘R, Translate, Alongside, Summarize, Ask, Don't Block Ads, PiP, Mute ⇧⌘M, Markdown, PDF, Screenshot — menu.rs
- [ ] Space: New, Previous, Next, list, Run Recipe, Edit, Show Folder, Move, Edit Profile, Delete — menu.rs
- [ ] History: Back ⌘[, Forward ⌘], Reopen ⇧⌘T, Recently Closed, Show All ⌘Y, Clear Browsing Data ⇧⌘⌫ — menu.rs
- [ ] Bookmarks: ⌘D, ⌥⌘B, up to 50 with icons, rebuilt on open; not listed for private windows — menu.rs, w/bookmarks.rs
- [ ] Develop: Inspector ⌥⌘I, Responsive ⌥⌘R, terminal items; Window: ⌘M, Zoom, tabs; Help: Tour, Licenses — menu.rs
- [ ] ⌘1–⌘9 are hidden menu items that still work — menu.rs
- [ ] Check marks and titles follow state on opening: reader, responsive, PiP, split, agent, compact, ads, translate, mute — w/mod.rs (validateMenuItem)
- [ ] Items that need a web page are disabled on new tab, settings and private windows as fits — w/mod.rs
- [ ] ⌘W order: settings, link preview, tab; in auxiliary windows it closes the window **(subtle)** — menu.rs
- [ ] Empty submenus show a disabled "No …" item — menu.rs
- [ ] Page context menu: link, image, selection and empty-area items differ; Translate/Summarize/Ask only on empty area — w/context_menu.rs, e8b4c00
- [ ] Open Link in Private Window; from a private window new windows are private — w/context_menu.rs
- [ ] Preview Link and Open Link in New Tab are sent through WebKit's own item, then the window it asks for is placed (2 s limit) **(subtle)** — w/context_menu.rs, 012a67a
- [ ] Download image/link in the context menu goes to Downloads — w/context_menu.rs, 96919b1

## 28. History, bookmarks, import, clearing data

- [ ] History window: search, period menu, Group by Site, pages in 200 at a time as you scroll — library.rs
- [ ] A new visit refreshes the list without moving scroll or selection **(subtle)** — library.rs, e7677d0
- [ ] Double-click or menu opens in a new tab; Copy URL; delete rows; delete a site's history after asking — library.rs
- [ ] Bookmarks window: search, rename, delete — library.rs
- [ ] Windows are kept on closing and titled with the profile when there are several; column widths are saved — library.rs, ui.rs
- [ ] Clear Browsing Data: kinds, period, profile (when several); Cancel is default; says when done; Clear History… opens it with history checked — site_data.rs
- [ ] Import: browser and its profile, items, target profile; reports new counts; guides to Full Disk Access — w/browser_import.rs
- [ ] A following sheet is shown only after the previous one has closed **(subtle)** — w/browser_import.rs

## 29. Notifications and recipes

- [ ] Web notifications reach Notification Center; same tag replaces; a click fronts the tab and fires the page's click — notifications.rs
- [ ] Notifications of closed pages are forgotten **(subtle)** — notifications.rs
- [ ] Recipe with `{{name=default}}` asks for values first; scheduled runs use defaults — w/recipes.rs
- [ ] Scheduled recipes run in the background and notify; click opens the conversation; missed runs run once at launch — w/recipes.rs
- [ ] Recipes in the Space menu, header menu and palette update together; Manage Recipes… opens settings — w/recipes.rs

## 30. Private windows

- [ ] Always dark with a purple address bar, whatever the theme — w/mod.rs
- [ ] No agent, terminal, spaces, dots, shortcuts, recent tabs, recipes, bookmarks in the Bookmarks menu, or import — w/mod.rs
- [ ] Not saved in the session, Recently Closed or history — session.rs, w/recently_closed.rs
- [ ] Palette, switcher and suggestions never mix private and normal tabs — w/palette.rs, w/address_suggestions.rs
- [ ] Camera, location and similar are asked each time; default "Don't Allow" still applies — prompts.rs, site_permissions.rs

## 31. Session restore

- [ ] Restores all windows: frame, tabs with history, pins, folders, collapse, split, spaces, column, terminals, sizes — session.rs
- [ ] Only shown tabs load; others load when first shown — w/tabs.rs
- [ ] Saved on load, switch, close, reorder and drag end; closing windows while quitting does not erase it **(subtle)** — session.rs, w/tabs.rs, 7d3370d
- [ ] Tabs whose first page never committed are kept with their URL **(subtle)** — session.rs, bda9004
- [ ] An unreadable tab does not shift the active, per-space or Split indices **(subtle)** — session.rs, c5961e7
- [ ] ⇧⌘T reopens at the old position with history, in its space (last 20) — w/recently_closed.rs
- [ ] Recently Closed lists 15 tabs and 5 windows; entries of a deleted space are dropped — w/recently_closed.rs, a235179
- [ ] Recently Closed icons do not resize the shared default favicon **(subtle)** — w/recently_closed.rs, 7e7c6d4
- [ ] A temporary profile saves nothing — session.rs, profile.rs

## 32. Accessibility & localization

- [ ] A tab row is one VoiceOver button named by its title, also in compact, with close and audio reachable — w/tab_list.rs
- [ ] Space headers read Collapse/Expand "name" and support Press and Show Menu — w/spaces.rs
- [ ] Settings switches and popups are named after their row — ui/form.rs, 2d3d5cb
- [ ] Reorder grips are hidden from VoiceOver; Move Up/Down do the same — w/agent_prompt_settings.rs
- [ ] VoiceOver reads the full address, not the shortened one — w/address_bar.rs
- [ ] The tour reads "Step n of m" — tour/mod.rs
- [ ] Split divider, sidebar edge and agent column edge have names — w/split.rs, w/sidebar.rs, w/chat_column.rs
- [ ] Reduce Motion makes every slide, fade, blink, swipe and highlight immediate; the space swipe switches on release **(subtle)** — ui.rs (animation_duration), w/space_swipe.rs
- [ ] Increase Contrast strengthens fills, resolved at draw time so it changes live **(subtle)** — ui.rs
- [ ] Custom buttons draw a focus ring that follows their shape and are in the key loop — ui/icon_button.rs
- [ ] 10 languages with long text wrapping; plurals and word order from catalogs; language changes after restart — i18n.rs, locales/
- [ ] Private WebKit/AppKit methods are checked first; the feature falls back quietly if missing **(subtle)** — swipe/cover.rs, w/picture_in_picture.rs, 9789c94
