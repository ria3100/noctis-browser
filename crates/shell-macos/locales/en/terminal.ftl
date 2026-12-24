terminal-close = Close Terminal
terminal-cancel = Cancel

terminal-strip-add = New Terminal

terminal-paste-title = Paste this text?
terminal-paste-warning = It may be run as a command.
terminal-paste = Paste
terminal-paste-more =
    { $lines ->
        [0] …and { $chars } more characters. It ends with:
        [one] …and { $chars } more characters on 1 more line. It ends with:
       *[other] …and { $chars } more characters on { $lines } more lines. It ends with:
    }
terminal-clipboard-read-title = Let a program in the terminal read the clipboard?
terminal-clipboard-read-warning = A program in the terminal is trying to read the clipboard. What it reads can be sent elsewhere, such as to another computer over SSH. The clipboard contains:
terminal-clipboard-read-allow = Allow
terminal-clipboard-read-deny = Don’t Allow

terminal-command-failed = Command failed (exit code { $code })
terminal-command-finished = Command finished
# Notification body: where the command ran, and how long it took.
terminal-notification-body = { $place } · { $elapsed }
terminal-of-space = Terminal of space “{ $name }”
terminal-elapsed-seconds = { $seconds } sec
terminal-elapsed-minutes = { $minutes } min { $seconds } sec
terminal-elapsed-hours = { $hours } hr { $minutes } min
terminal-close-window = Close Window
terminal-quit = Quit
terminal-turn-off = Turn Off
terminal-close-running-title-terminal = Close this terminal?
terminal-close-running-title-window = Close this window?
terminal-close-running-title-quit = Quit Noctis?
terminal-turn-off-running-title = Turn off the terminal?
terminal-close-running-message =
    { $count ->
        [one] A program is still running in a terminal. Closing ends it.
       *[other] Programs are still running in { $count } terminals. Closing ends them.
    }
