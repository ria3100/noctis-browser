terminal-close = Close Terminal
terminal-cancel = Cancel

terminal-strip-page = Page
terminal-strip-current-tab = Terminal of the current tab
terminal-strip-current-tab-named = Terminal of the current tab ({ $title })
terminal-strip-add = Add Space Terminal

terminal-paste-title = Paste this text?
terminal-paste-warning = It may be run as a command.
terminal-paste = Paste

terminal-command-failed = Command failed (exit code { $code })
terminal-command-finished = Command finished
# Notification body: where the command ran, and how long it took.
terminal-notification-body = { $place } · { $elapsed }
terminal-of-tab = Terminal of tab “{ $title }”
terminal-of-space = Terminal of space “{ $name }”
terminal-elapsed-seconds = { $seconds } sec
terminal-elapsed-minutes = { $minutes } min { $seconds } sec
terminal-elapsed-hours = { $hours } hr { $minutes } min
terminal-close-tab = Close Tab
terminal-close-tabs = Close Tabs
terminal-close-window = Close Window
terminal-quit = Quit
terminal-close-running-title-terminal = Close this terminal?
terminal-close-running-title-tab = Close this tab?
terminal-close-running-title-tabs = Close these tabs?
terminal-close-running-title-window = Close this window?
terminal-close-running-title-quit = Quit Noctis?
terminal-close-running-message =
    { $count ->
        [one] A program is still running in a terminal. Closing ends it.
       *[other] Programs are still running in { $count } terminals. Closing ends them.
    }
