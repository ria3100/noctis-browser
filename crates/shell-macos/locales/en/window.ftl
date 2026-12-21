window-toolbar-address = Address
window-toolbar-navigation = Show or Hide Tabs, Back, Forward, Reload
window-toggle-tabs = Show or hide tabs
window-back = Back
window-forward = Forward
window-reload = Reload
window-stop-loading = Stop loading
window-agent = Agent
window-agent-open = Open the agent
window-agent-close = Close the agent

window-new-tab = New Tab
window-new-tab-label = New Tab
window-new-window = New Window
window-history = History
window-bookmarks = Bookmarks
window-downloads = Downloads
window-settings = Settings…
window-responsive-design-mode = Responsive Design Mode
window-show-web-inspector = Show Web Inspector
window-terminal = Terminal
window-more = More
window-zoom = Zoom
window-zoom-out = Zoom out
window-zoom-in = Zoom in
window-full-screen = Full screen

window-address-placeholder = Search or enter website name
window-address-placeholder-private = Private Browsing — Search or enter website name
window-fill-password-help = Fill a password
window-fill-password-title = Fill password for { $host }
window-fill-password-message = Control-click the user name field and choose AutoFill › Passwords… to fill in a password saved in the Passwords app.
window-fill-password = Fill
window-fill-password-no-field = This page has no password field to fill.
window-reader-mode = Reader mode
window-translate = Translate
window-ad-blocking = Ad blocking
window-add-bookmark = Add bookmark
window-secure-connection = Secure connection
window-translate-page = Translate page
window-translating = Translating (click to show the original)
window-show-original = Show original
window-blocker-off = Not blocking on { $domain } (click to block)
window-blocker-on = Blocking ads and trackers on { $domain } (click to stop)
window-popups-blocked = Pop-ups blocked on this page
window-popups-open = Open { $url }
window-popups-always-allow = Always Allow Pop-ups on { $site }

# Inserted as { $what } into the site permission prompt, e.g. "example.com wants to use your camera".
window-permission-camera = your camera
window-permission-microphone = your microphone
window-permission-camera-and-microphone = your camera and microphone
window-permission-location = your location

# File name for a PDF export of a page without a title.
window-pdf-default-name = Page

window-open-link-in-new-tab = Open Link in New Tab
window-open-link-in-private-window = Open Link in Private Window
window-open-image-in-new-tab = Open Image in New Tab

window-find-placeholder = Find on page
window-find-previous = Find previous (⇧⌘G)
window-find-next = Find next (⌘G)
window-find-close = Close (Esc)

window-search = Search
window-palette-placeholder = Search tabs, commands, bookmarks and history
window-palette-open-hint = ↩ New Tab   ⇧↩ This Tab   ⌥↩ Split View   ⌘↩ Preview
window-palette-private = Private
window-palette-tab = Tab · { $space }
window-palette-search = Search { $engine } for “{ $query }”
window-palette-open = Open { $url }
window-palette-ask =
    { $known ->
        [yes] Ask { $agent } about this page: { $query }
       *[no] Ask the agent about this page: { $query }
    }
window-palette-terminal = Run “{ $command }” in a new terminal

window-new-tab-page-placeholder = Search with { $engine } or enter a URL
window-new-tab-page-add-shortcut = Add Shortcut
window-new-tab-page-edit-shortcut = Edit Shortcut
window-new-tab-page-edit-shortcut-menu = Edit Shortcut…
window-new-tab-page-delete = Delete
window-new-tab-page-done = Done
window-new-tab-page-cancel = Cancel
window-new-tab-page-name = Name

window-ai-summarize-page =
    { $known ->
        [yes] Summarize This Page with { $agent }
       *[no] Summarize This Page with the Agent
    }
window-ai-ask-about-page =
    { $known ->
        [yes] Ask { $agent } About This Page
       *[no] Ask the Agent About This Page
    }
window-ai-explain-selection-inline = Explain Selection Here
window-ai-explain-selection =
    { $known ->
        [yes] Ask { $agent } to Explain Selection
       *[no] Ask the Agent to Explain Selection
    }
# Sent to the agent as the user's message, followed by the quoted selection.
window-ai-explain-selection-prompt = Explain the following part of this page.

window-peek-open-in-tab = Open in Tab
window-peek-close = Close preview
window-peek-close-tooltip = Close preview (Esc)
window-peek-link = Preview Link

# Device name in the responsive design mode menu, e.g. "iPad Air 11-inch".
window-responsive-device-size = { $model } { $inches }-inch
window-responsive-rotate = Rotate
window-responsive-scale = Screen scale (devicePixelRatio)
window-responsive-iphone-user-agent = iPhone user agent
window-responsive-done = Done
window-responsive-custom = Custom

window-theme-system = Match System
window-theme-light = Light
window-theme-dark = Dark
window-translation-engine-system = macOS Translation (On Device)
window-translation-engine-claude = Claude Code
window-translation-engine-agy = Antigravity

window-split-divider = Split View width
window-split-view = Split View
window-split-stop = Exit Split View
window-split-with-current = Split View with Current Tab
window-tab-reload = Reload
window-tab-duplicate = Duplicate Tab
window-tab-copy-url = Copy URL
window-tab-add-bookmark = Add Bookmark
window-tab-remove-bookmark = Remove Bookmark
window-sleep-tab = Put Tab to Sleep
window-close-tab = Close Tab
window-agent-approval-title = Agent confirmation
window-agent-approval-site = { $agent } wants to “{ $action }” on { $site }
window-agent-approval-risk = { $agent } wants to do this: { $reason }
window-find-case-sensitive = Match Case
window-copied-page-url = Copied page URL
window-copied-markdown-link = Copied Markdown link
screenshot-select-hint = Drag to select an area. Press Esc to cancel.
screenshot-saved = Copied the screenshot and saved it to { $folder }
screenshot-copied = Copied the screenshot
screenshot-failed = Couldn’t take a screenshot
# File name of a screenshot; date and time come as 2026-12-19 and 16.40.12.
screenshot-file-name = Screenshot { $date } at { $time }
