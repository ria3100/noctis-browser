# noctis features

A list of noctis features. Every action is also available from the menu bar.

## Window and layout

- The title bar and toolbar are combined into a single row. Pages are shown on a rounded panel slightly smaller than the window.
- The toolbar, sidebar, new tab page, agent column and bottom terminal show a blurred view of the desktop behind them. They are slightly less translucent when the window is active and more translucent when it is inactive.
- The theme can be System, Light or Dark in Settings.
- Settings (⌘,) opens inside the main window rather than in a separate window. The categories General, Appearance, Tabs, Agent, Privacy, Extensions and Site Permissions appear where the sidebar is, and their settings appear where the page is. Close it with the × at the top right of the category column or with Esc (it also closes when you switch to another tab). While Settings is open, the address bar shows a URL such as `noctis://settings/general`, and entering such a URL (e.g. `noctis://settings/privacy`) in the address bar opens it. Entering any other URL closes Settings and opens that page.
- Private windows are distinguished from normal windows by a dark appearance and a purple address bar. They keep no history and do not share cookies or other data with other windows.
- **Default browser**: noctis can be chosen as the default web browser (Make Default… under General in Settings, which asks macOS to confirm, or in System Settings). Links and HTML files opened from other apps open in new tabs of the front window (a new window if there is none, or the first window after the first-launch tour).
- **Tour**: On first launch, a short tour is shown before the browser window opens: welcome, importing bookmarks and history from another browser, appearance and basics (theme, the first space's color, search engine, ad and tracker blocking, cookie consent rejection, with a live preview of the window), agents and terminal (whether Claude Code and Antigravity are installed, connecting external agents, and "Use terminal"), and done. Each choice is saved right away, so leaving early keeps what was changed. Esc or Skip ends it and opens the browser window. The tour window is always dark and uses the UI language. Show it again from Help > Show Tour… or with the Tour button under General in Settings. People who already used noctis do not get it automatically.
- The UI is available in English, Japanese, Simplified Chinese, Traditional Chinese, Korean, German, French, Spanish, Italian and Brazilian Portuguese. It follows the system language by default; Language under General in Settings chooses another one, applied on the next launch (a Restart button appears).
- The window position and size, open tabs, sidebar visibility, per-tab visibility of the agent column and terminal, and their widths and heights are restored on the next launch.

## Tabs and sidebar

- Tabs are listed vertically in the sidebar and can be reordered by dragging. The close button appears only on the hovered tab (in the narrow icon-only view, it appears at the top left of the hovered tab's icon).
- A blinking yellow dot appears at the right end of a tab while an agent is operating the tab, while an agent is replying in the tab's conversation, or while Claude Code or a similar tool is running in the tab's terminal (tools that send OSC 9;4 progress reports). While Claude Code or similar is running in a space terminal, the same dot blinks at the right end of the space name in the sidebar (left of the collapse arrow).
- The sidebar can be resized. Below a certain width it switches to a compact icon-only view (this can also be toggled from the View menu).
- Tabs playing audio are marked and can be muted.
- **Widgets**: Rounded cards at the bottom of the sidebar show the following (not shown in the narrow icon-only view or when the sidebar is hidden). Choose which widgets to show and their order under Appearance in Settings (up/down buttons and switches), or by right-clicking a widget.
  - Agent: tabs where an agent is operating or replying, tabs and space terminals where Claude Code or similar is running, and tabs waiting for action confirmation (orange). Clicking one moves to that tab or terminal (or to the agent column if it is waiting for confirmation). Shown only while something is running.
  - Downloads: downloads in progress (with progress) and those finished within the last 5 minutes (click to open). Shown only when there are any.
  - Media: tabs playing audio, with play/pause and mute buttons; clicking one moves to that tab. A tab paused from the widget stays in the widget until the tab is closed.
  - Clock: always shown. Up to 3 lines; for each line you can choose the date format (`H:mm`, `EEEE, MMMM d`, etc.; the defaults follow the UI language; empty lines are hidden), text size and weight, and for the whole widget the typeface (standard, rounded, monospaced, serif) and alignment (left, center).
- Right-clicking a tab offers Pin, Folder, Split View, Sleep and Close.
- **Pinning**: Pinned tabs are listed at the top of the space and show a pin instead of the close button (click it to unpin). They persist across launches.
- **Folders**: Group tabs within a space. Click the header to collapse; right-click to rename or delete. Dragging a tab onto a folder header or onto a tab inside a folder moves it into the folder; dragging it onto a tab outside the folder or to the very bottom of the list moves it out (dropping into a collapsed folder expands it; pinned tabs cannot go into folders).
- **Grouping tabs from the same site**: Outside pinned tabs and folders, when there are 3 or more tabs from the same site (host name, ignoring a leading www.), a header (favicon, name, count) appears at the position of the first tab and the tabs are indented beneath it. Once grouped, the group remains even if it drops to 2 tabs, and is dissolved when only 1 remains. The header name is the part of the tab titles that matches the host name (the "GitHub" in "… · GitHub"), or else a leading or trailing part shared by all the tab titles, or else the host name; that part is omitted from the titles of the tabs inside. Click the header to collapse (switching to a tab inside a collapsed group expands it). Right-click it for Close All, Move to New Folder and Don't Group This Site. This can be toggled under Tabs in Settings (on by default), where sites set not to be grouped can also be restored. Tabs in a Split View pair and private windows are not grouped.
- **Split View**: View > Split View opens a new tab to the right of the current tab and splits the view left and right (to pair with another tab, right-click that tab and choose Split View with Current Tab; you can also drag a tab in the sidebar and drop it on the middle of another tab's row, which puts the target tab on the left and the dragged tab on the right). In the sidebar, the two tabs are stacked (left tab on top, right tab below) and grouped with a background and border (dragging one tab onto the other's position swaps sides; dragging it outside the pair ends Split View and moves it there; you can also end Split View by right-clicking a tab; switching to a paired tab inside a collapsed folder expands the folder automatically). The address bar in the toolbar also splits, with each half placed directly above its page (positioned as if the split were 50:50); the side not in focus shows its URL (click it to make it the focused side). Each address bar has back, forward and reload buttons for its page on its left (the toolbar's own back, forward and reload buttons on the left are hidden during Split View). The side you click becomes the focused side. Drag the divider to change the widths; it snaps to 50:50 near the center (double-click to reset to 50:50). The pairing and widths persist across launches.
- **Sleep**: Tabs not shown for 30 minutes have their page closed to free memory, and are reloaded the next time they are shown (can be toggled in Settings).
- **Open terminal and agent in new tabs**: When turned on under Tabs in Settings, opening a new tab also opens the bottom terminal and the agent column in that tab (off by default; the agent is excluded in private windows).

## Spaces

- Tabs, site data such as cookies, history, bookmarks, site permissions and new tab shortcuts are kept separate per space (the initial space is Personal).
- Tabs from all spaces are listed in the sidebar, grouped by space.
- Spaces can have a name, icon and color. Deleting a space also deletes its data.

## Address bar and search

- A capsule-shaped address bar. Entering a URL opens it; anything else is searched. Clicking it selects all of its contents.
- While typing, suggestions come from bookmarks and history.
- On pages with a password field, a key button appears in the address bar (it also appears or disappears for fields added after loading). Clicking it opens the macOS Passwords app (also available from Edit > Open Passwords App). Browsers built on WKWebView cannot read iCloud Keychain passwords, so there is no autofill.
- The search engine can be Google (default), Bing, DuckDuckGo, Yahoo! JAPAN or Brave Search (in Settings).
- The lock icon shows the connection security and certificate. Certificate errors are reported on a warning page, and an exception can be allowed.

## New tab page

- Empty tabs show a search field and shortcuts. This page is also shown at launch when there are no tabs to open.
- Each space has up to 10 shortcuts, shown with the site icon and title. Right-click to edit or delete.

## Viewing and interacting with pages

- Find in page (a Liquid Glass bar), zoom, reload, and back/forward (two-finger swipe).
- The URL of the hovered link is shown at the bottom left of the page.
- **Link preview**: Shift-clicking a link (or choosing Preview Link from the context menu) shows it over the page without opening a new tab. Click outside or press Esc to close; Open in Tab turns it into a normal tab.
- **Reader mode** (View > Reader Mode, ⇧⌘R, or the address bar button): Shows only the article text in readable typography, overlaid on the page (ads and menus removed; follows light and dark). The text is extracted with dom_smoothie (a Rust port of Readability.js, used by Firefox Reader View). Links inside open in the tab (⌘ for a new tab), and Reader mode closes when you navigate to another page.
- **Save as Markdown** (File > Save as Markdown to Working Folder, or the same button in Reader mode): Converts the article to Markdown and saves it as `<date>-<title>.md` in `clips/` in the space's working folder (with title, URL and save time at the top). Agents in the space terminal can read it too. Not available in private windows.
- **Translate page**: Translates on-device using macOS's translation feature. If you choose Claude Code (Haiku) or Antigravity (Gemini 4 Hydrogen) under Translation in Settings, translation is requested from that agent's lightweight model. Translations are remembered per page, so the same text is not requested twice. Remembered translations are discarded when you leave the page, close the tab, or after 30 minutes of inactivity (private windows use macOS translation). Translate Side by Side shows each paragraph's translation below the original. The translate button in the address bar also toggles between translation and the original (it is blue while translated).
- **Explain in place**: Right-click selected text and choose Explain Selection in Place to show a short explanation right below it. It uses Apple Intelligence and runs on-device (on Macs where it is unavailable, it suggests explaining with an agent instead).
- Pages can be **exported as PDF**.
- Dialogs from pages (alert, confirm, prompt, file selection) are shown as sheets.
- Web notifications are delivered to macOS Notification Center.
- **Downloads page** (`noctis://downloads`, View > Show Downloads ⌥⌘L): Lists downloads by day with search, opening the file or the page it came from, Show in Finder, stopping, and removing entries (files stay). The list is kept across launches (not for private windows), and files that no longer exist are marked as deleted. While downloads run or for an hour after one ends, a toolbar button shows overall progress as a ring and opens a panel with recent downloads.
- The **Web Inspector** can be opened inside noctis.
- **Responsive Design Mode** (Develop menu, ⌥⌘R): Shows the page at the sizes of popular iPhone, iPad and MacBook models. Orientation, display scale and an iPhone User Agent can also be selected. It also works with the Web Inspector docked.

## Ad and tracker blocking

- Blocks loads from well-known ad, analytics and tracker domains (toggled as a whole in Settings; on by default).
- Filter lists (EasyList, EasyPrivacy, AdGuard Japanese) block ad and tracker loads and hide ad slots. EasyList Cookie hides cookie consent banners (without clicking consent buttons). The lists are fetched from their sources at launch and refetched every 4 days, then converted into WebKit rules (list syntax that WebKit cannot express is not used). The first time the lists are fetched, they do not apply to pages opened before that, so reload those pages.
- **Reject cookie consent**: On sites using major consent management platforms (OneTrust, Didomi, Cookiebot, Usercentrics), noctis looks for the platform for 15 seconds after loading finishes and answers "reject all" through the platform's JavaScript API (without clicking buttons). It does not answer on sites where you have already accepted or rejected, or where blocking is disabled with the shield button in the address bar. Banners from other platforms are only hidden. Can be toggled under Privacy in Settings (on by default).
- A site set to "don't block" is exempted from filter list rules in all spaces (because list rules are shared across spaces). Toggling this rebuilds the lists, and the site's tabs are reloaded when that finishes.
- The shield icon in the address bar (or the View menu) disables blocking per domain for the open page. This is saved per space.

## Web extensions

- Web extensions can be installed from a Chrome Web Store extension page URL, from a file (.crx, ZIP, or a folder containing manifest.json), or from Safari extensions bundled in installed apps (Extensions in Settings). Firefox extensions are not supported.
- Before installing, noctis shows the sites and permissions the extension reads and writes, and any permissions noctis (WebKit) does not support, and asks for confirmation. Parts that use unsupported permissions do not work.
- Extension settings and stored data are separate per space, and extensions can be enabled or disabled per space. In private windows, only allowed extensions run.
- Extension buttons are collected under the puzzle button in the toolbar; those set to Show in Toolbar are placed in the toolbar. They are also available from the Extensions menu in the menu bar.
- Extensions installed from the Chrome Web Store are checked for updates once a day.
- Removing an extension also deletes the settings (`chrome.storage`) and data it saved in all spaces. Data of the extension's pages (local storage, etc.) is deleted at the next launch.

## Command palette

- ⌘K brings up tabs (across all windows and spaces), menu actions, bookmarks and history, search, and questions to AI, using only the keyboard.

## History, bookmarks and browsing data

- History and bookmarks can each be viewed in a list window. History can be cleared for a chosen time range.
- Cache, cookies and site data can be cleared (in Settings). Data saved by web extension pages is cleared as well.

- **Import from other browsers** (File > Import from Other Browsers…): Adds bookmarks and history from Safari, Chromium-based browsers (Chrome, Arc, Brave, Edge, Vivaldi, Opera; per profile) and Firefox-based browsers (Firefox, Zen) to the chosen space. Duplicate URLs are merged (history keeps the latest visit time and the higher visit count), and folders are flattened. The source browser may stay open. Reading Safari data requires granting noctis Full Disk Access in System Settings (noctis shows guidance if it is missing). Not available in private windows.

## Site permissions

- Permissions for notifications, camera, microphone, location and AI actions are saved per site and per space.
- Under Site Permissions in Settings (noctis > Site Permissions…, `noctis://settings/site-permissions`), permissions can be changed or removed from a list. The last access time is shown as well.

## Bottom terminal

- A Ghostty (libghostty) terminal can be opened at the bottom of the window. Its height is adjustable.
- **Use terminal** (Settings > General, and the tour): when off, the bottom terminal and everything for it are hidden (its menu item and shortcut, the "…" menu item, the "Page" item in the terminal strip, and the "open the terminal in new tabs" setting). Space terminals stay available, but closing Settings with the setting off closes every terminal panel in all windows (the shells keep running); while any is open, the setting's description says so. On by default for people who used noctis before the setting existed; new users choose it in the tour (off if they skip it).
- The terminal is per tab. Switching tabs switches to that tab's terminal, and closes it if the tab has none open (in Split View, the left tab's terminal is used). The shell starts in the tab's space working folder (`~/noctis/<space name>`; the home folder in private windows) and exits when the tab is closed. The open/closed state persists across launches (the shell is started fresh).
- **Space terminals**: Besides the per-tab terminals, each space can have its own terminals. Add one with "+" in the strip at the top edge of the terminal (or View > Add Space Terminal, ⌃⌥`), and use the strip to switch between "Page" (the current tab's terminal) and space terminals. Strip items look like sidebar tabs: the selected one is filled, and hovering shows × to close it. Items running Claude Code or similar show a blinking yellow dot. The shell starts in the space's working folder `~/noctis/<space name>` (the folder name is lowercase snake_case, e.g. "My Work" → `my_work`; renaming the space also renames the folder). While a space terminal is selected, it stays open when you switch to other tabs in the same space. Close it with the × on the strip item, from the context menu, or with `exit` in the shell. It exits when the app quits or the space is deleted (the working folder is not deleted). Not available in private windows.
- **Notification when a command finishes**: When a command that took 10 seconds or more finishes and you are not looking at that terminal (you are on another tab or space, the terminal is closed, or noctis is in the background), a macOS notification is shown (with the exit code if it failed). Clicking it brings up that window, tab and terminal. Command completion is detected through Ghostty shell integration. Not shown for terminals in private windows.
- **Agent files in the working folder** (written in English): When a space terminal is opened, noctis places these files in the working folder: `AGENTS.md` (instructions for agents, with a section for adding the space's purpose and so on), `CLAUDE.md` (just imports `@AGENTS.md`), `.mcp.json` (settings for the noctis MCP server), `.claude/settings.json` (lets Claude Code use noctis from `.mcp.json` without confirmation), and `.agents/plugins/noctis/` (a folder plugin for Antigravity, since agy does not read `.mcp.json`). Only missing files are created; files you have edited are not overwritten. Missing files are also recreated each time a space terminal is opened and when noctis launches (for existing working folders only). Launching Claude Code or similar in a space terminal or tab terminal connects it to noctis through `.mcp.json`, letting it read and operate that space's tabs. The connection key is not written to any file; it is passed only through environment variables (such as `NOCTIS_AGENT_TOKEN`) in noctis terminals (space terminals and tab terminals, excluding private windows). The connection goes to the space's single external agent conversation, and action confirmations appear in the agent column.

## Agent

Chat with local AI agents in the column on the right side of the window. Agents can read and operate pages. Toggle the column with the button at the right end of the toolbar (left of "…").

The column's visibility and conversation are per tab. Switching tabs switches to that tab's conversation (in Split View, the left tab's). Closing a tab keeps its conversation, which can be reopened from the conversation list in the column. The link between tabs and conversations persists across launches.

- **Supported agents**: Claude Code and Antigravity (agy). They are not bundled with noctis; noctis launches the copies the user has installed.
- **Scope**: Only the tabs of one space. Tabs in other spaces are neither visible nor operable.
- **Unobtrusive operation**: Even when operating background tabs, agents do not switch the view, move the cursor or steal focus.
- **Page tools**: Getting page structure, text and screenshots; clicking, typing, selecting and scrolling; opening and closing tabs; searching history and bookmarks. There are also Web Inspector-like tools (HTML, elements, console, network). Agents can also query a site's API with the page's cookies (fetch), put a file from the space's working folder into a file field (upload_file; files outside the working folder cannot be passed), and send several calls at once (batch; each call is confirmed individually, and it stops at the first error). For developers, there are tools to send Web Inspector protocol commands directly (devtools_command), return fixed responses for or block requests matching a URL (network_mock), save network traffic as HAR to `har/` in the working folder (har_export; recording starts from the first call), and change the viewport size, User Agent, light/dark and CSS media (emulate; the viewport size appears as Responsive Design Mode). These attach the tab's Web Inspector without showing a window (private API). Mocks, appearance, viewport size and User Agent are restored when the conversation is closed (for external agents, when the connection drops).
- **More page tools**:
  - Pointer and keys: clicking with the right or middle button, double clicks, modifier keys and coordinates; hovering (hover); dragging between elements or points (drag; HTML drag and drop or pointer events).
  - Waiting (wait_for): for text, a CSS selector, a role and name, or a URL pattern, until it is visible, hidden, enabled or gone (up to 50 seconds).
  - Screenshots: of an element, a region or the whole page, at full resolution, optionally saved to `screenshots/` in the working folder. upload_image drops an image from the working folder (or the last screenshot) on an element or file field (confirmed every time). gif_creator records the tab while the agent works and saves a GIF to `gif/`.
  - Flows: flow_start records the agent's page actions, flow_save stores them in `flows/` with chosen values as parameters, and flow_run replays them, finding elements again by role, name and selector. Flows are used only through agent tools.
  - run: a JavaScript program that calls the other tools in a loop. It runs in a hidden page that cannot reach the network, and each tool call is checked and confirmed as on its own.
  - Developer tools: network_mock can also answer at the response stage, delay, fail with a network error, match the request body, serve a file from the working folder, or change the request before it is sent. network_response returns recorded responses with their bodies, devtools_events returns Web Inspector protocol events, and performance returns page metrics, records a timeline, takes heap snapshots (saved to `perf/`) and runs garbage collection. emulate also sets reduced motion, contrast, JavaScript, images, the cache, extra request headers, a script run before every load and text replacement.
  - cookies: reads, sets and deletes the cookies of the tab's site only; confirmed every time, reads included.
  - browser_config: the browser version, content blocking and the agent's confirmation settings.
- **Confirmation**: Before actions that change the page (click, type, key, select, scroll; navigate, back, forward, reload; open or close tabs; run JavaScript), noctis asks per site (Allow on This Site or Don't Allow; the answer is kept in the space's site permissions). It does not ask when there is no site, such as on a blank page. Don't Confirm Page Actions in the agent column's "…" menu skips confirmation.
  - **Always confirmed** (asked every time, even with a site permission or "don't confirm"): clicking, or pressing Enter on, buttons or links labeled with words like purchase, delete or cancel subscription; typing into password or card fields; submitting forms that contain passwords or card details; running JavaScript that touches cookies, stored data (localStorage, etc.) or network (fetch, XMLHttpRequest, WebSocket, etc.); requests other than GET and HEAD (the content to be sent is shown); passing files to a file field (the file names are shown); Web Inspector commands that touch cookies, stored data or script execution (Runtime, Debugger, DOMStorage, IndexedDB, Storage, and cookie commands).
  - **Not confirmed**: read-only tools (page structure, text, screenshots, HTML, elements, console, network list, tab list, history and bookmark search, wait), GET and HEAD requests, and saving HAR.
  - **Values never returned**: the values of password fields, card number, security code and expiry fields, and one-time code fields are replaced with "filled" or "(hidden)" even in read tools. However, JavaScript that has passed confirmation can read anything in the page.
- **Agent features**:
  - A space can have multiple agents. Conversations survive restarts.
  - Model and thinking depth can be selected.
  - With Claude Code, browser operations can be delegated to a Haiku subagent.
  - Multiple tabs can be attached to a question.
  - Page summaries and questions, and explanations of selected text, can be requested from menus and the context menu.
- **Quick prompts**: When there is no conversation yet, the conversation view shows prompt buttons (by default "Summarize this page", "Explain it simply" and "Compare tabs") and a gear. Clicking a button sends the preset prompt to the agent along with the target tabs (you can choose to send immediately or to put it in the input field). The target is Current Page, Current Page and One Other Tab (in Split View, the two tabs; otherwise one chosen from a menu), All Tabs in Space, or None. Prompts can be added, edited, reordered and deleted under Agent in Settings (opened from the gear), and are shared across all spaces. Not shown in external agent conversations.
- **Recipes**: Save a prompt that worked, together with its space and agent (Claude Code or Antigravity), and run it again. Run recipes from View > Run Recipe, the command palette, or by right-clicking a space header in the sidebar. Writing `{{name}}` or `{{name=default}}` in the prompt asks for a value when the recipe runs. Recipes can also run daily, weekly (day and time) or every 1/3/6/12 hours (only while noctis is running; runs missed while it was quit are run once at the next launch), and show a macOS notification when done (clicking it opens the conversation; a notification is also shown when an action is waiting for confirmation). Recipes can be added, edited and deleted under Agent in Settings, and Make This Conversation a Recipe… in the agent column's "…" menu creates one from the conversation's first prompt.
- **Connections from external agents**: Other MCP-capable agents can connect with the same tools. Under External Agents in Agent settings, noctis can be registered in or removed from the configuration of Claude Code (registered with `claude mcp add`), Codex (`~/.codex/config.toml`), Cursor (`~/.cursor/mcp.json`) and Gemini CLI (`~/.gemini/settings.json`) (only noctis's entry in the file is changed). No key is written to the configuration; the first time a program connects, noctis asks whether to allow it and which space to connect it to (programs are identified by path, and for node and similar, the script path is checked too; a program is treated as the same even if an update changes its version folder). Allowed programs then connect to that space's external agent conversation without asking, and can be revoked in the same section of Settings. noctis accepts connections from launch.
