settings-title = Settings
settings-window-title = Settings - { $pane }
settings-close = Close Settings
settings-close-tooltip = Close Settings (Esc)

settings-pane-general = General
settings-pane-appearance = Appearance
settings-pane-tabs = Tabs
settings-pane-agent = Agent
settings-pane-privacy = Privacy
settings-pane-extensions = Extensions
settings-pane-site-permissions = Site Permissions

settings-language = Language
settings-language-description = Takes effect after noctis restarts. The same setting as Language & Region in System Settings.
settings-language-system = Match System
settings-language-restart-title = Restart to apply the new language
settings-language-restart = Restart

settings-search = Search
settings-search-engine = Search engine
settings-search-engine-description = Used when you type something other than a URL in the address bar
settings-translation = Translation
settings-page-translation = Page translation
settings-page-translation-description = Choosing an agent asks its lightweight model to translate (private windows use macOS translation)

settings-theme = Theme
settings-theme-description = Private windows are always dark
settings-sidebar-widgets = Sidebar Widgets
settings-clock = Clock

settings-tab-sleep = Put unused tabs to sleep
settings-tab-sleep-description = Closes the pages of tabs not shown for this long to free memory (they reload when shown). Tabs playing audio, using the camera, microphone or screen sharing, or in Picture in Picture don’t sleep
settings-tab-sleep-never = Never
settings-tab-sleep-minutes = { $minutes } minutes
settings-tab-sleep-hours = { $hours ->
    [one] 1 hour
   *[other] { $hours } hours
}
settings-new-tab = New Tab
settings-new-tab-terminal = Open the terminal
settings-new-tab-terminal-description = Opening a new tab also opens the bottom terminal in that tab
settings-new-tab-agent = Open the agent
settings-new-tab-agent-description = Opening a new tab also opens the agent column in that tab (except in private windows)

settings-content-blocking = Block ads and trackers
settings-content-blocking-description = Stops ads and trackers and hides cookie consent banners (uses the EasyList, EasyPrivacy, EasyList Cookie and AdGuard Japanese lists, fetched again every 4 days). Turn it off for a site with the shield button in the address bar.
settings-browsing-data = Browsing Data
settings-cache = Cache
settings-site-data = Cookies and site data
settings-site-data-description = Signs you out of sites
settings-clear = Clear…
settings-development = Development
settings-use-terminal = Use terminal
settings-use-terminal-description = Lets you open a terminal at the bottom of the window
settings-use-terminal-description-closing = Lets you open a terminal at the bottom of the window. Open terminals close when you close Settings
settings-close-window-shortcut = Close windows with ⇧⌘W
settings-close-window-shortcut-description = When off, ⇧⌘W does nothing, so a window isn’t closed by mistake. File > Close Window still works.
settings-tour = Tour
settings-tour-description = The introduction shown on first launch
settings-tour-show = Show Tour…
settings-default-browser = Default browser
settings-default-browser-description = Opens links from other apps in noctis
settings-default-browser-is-default = noctis is your default browser
settings-default-browser-make = Make Default…
settings-page-zoom = Page Zoom
settings-default-zoom = Default zoom
settings-default-zoom-description = Zoom for pages without their own zoom. Zooming a page remembers it for that site (not in private windows)
settings-site-zoom-reset = Reset
settings-terminal = Terminal
settings-terminal-theme = Theme
settings-terminal-theme-description = Colors and background of the terminal. Settings here override your Ghostty config (~/.config/ghostty/config)
settings-terminal-theme-dark = Dark
settings-terminal-theme-light = Light
settings-terminal-theme-system = Match System
settings-terminal-theme-name = Ghostty theme
settings-terminal-theme-name-description = A theme name such as “Nord”, or “light:A,dark:B” for both
settings-terminal-font = Font
settings-terminal-font-size = Font size
settings-terminal-scrollback = Scrollback
settings-terminal-scrollback-description = Memory kept for lines scrolled out of view
settings-terminal-option-as-meta = Use Option as Meta
settings-terminal-option-as-meta-description = Option combinations send Meta (Esc) instead of typing special characters
settings-terminal-notify = Notify when long commands finish
settings-terminal-notify-description = Shows a notification when a command that ran for a while finishes while you aren’t looking
settings-terminal-from-ghostty = Ghostty config
settings-terminal-points = { $size } pt
settings-terminal-megabytes = { $size } MB
settings-agent-confirm = Actions to Confirm
settings-agent-confirm-description = Actions that may be hard to undo (pressing buttons such as Buy or Delete, submitting forms, sending requests with cookies, scripts that read cookies or storage) are always confirmed
settings-agent-confirm-site = First Time on Each Site
settings-agent-confirm-risky = Only Hard-to-Undo Actions
settings-search-suggestions = Search Engine Suggestions
settings-search-suggestions-description = Sends what you type in the address bar to the search engine to show its suggestions (Google, DuckDuckGo and Brave Search). Never in private windows
settings-terminal-prevent-sleep = Prevent Sleep While Running
settings-terminal-prevent-sleep-description = Keeps the Mac awake while a terminal runs a command or an agent is working. The display can still turn off.
