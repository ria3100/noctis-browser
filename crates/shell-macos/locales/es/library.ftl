library-history = History
library-bookmarks = Bookmarks
library-history-in-space = History ({ $space })
library-bookmarks-in-space = Bookmarks ({ $space })
library-search-history = Search History
library-search-bookmarks = Search Bookmarks
library-column-title = Title
library-column-url = URL
library-column-time = Date
library-column-name = Name
library-open-in-new-tab = Open in New Tab
library-copy-url = Copy URL
library-delete-from-history = Delete from History
library-rename-row = Rename…
library-delete-from-bookmarks = Delete from Bookmarks
library-cancel = Cancel

library-rename-bookmark = Rename Bookmark
library-rename = Rename

library-clear-history = Clear History…
library-clear-history-title = Clear history?
library-clear-history-message = Removes the pages you visited in the chosen period from your history.
library-clear-last-hour = The Last Hour
library-clear-today = Today
library-clear-today-yesterday = Today and Yesterday
library-clear-all = All History
library-clear = Clear

library-downloads = Downloads
library-downloads-clear = Clear
library-downloads-clear-tooltip = Removes finished downloads from the list (the files stay)
# File name used when a download has no name of its own.
library-download-default-name = download
library-download-progress = { $completed } of { $total }
library-download-cancel = Stop
library-download-show-in-finder = Show in Finder
library-download-failed = Failed
library-download-cancelled = Stopped

library-import-title = Import from Another Browser
library-import-message = Adds bookmarks and history to the chosen space (URLs already there are skipped, and folders are flattened). You don’t need to quit the other browser.
library-import-confirm = Import
library-import-field-browser = Browser:
library-import-field-items = Import:
library-import-field-space = Space:
library-import-none = No browsers to import from
library-import-none-message = No data was found for Safari, Chromium-based browsers (Chrome, Arc, Brave, Edge, Vivaldi, Opera) or Firefox-based browsers (Firefox, Zen).
library-import-browser-profile = { $browser } ({ $profile })
library-import-done = Imported from { $browser }
library-import-done-bookmarks =
    { $bookmarks ->
        [one] 1 new bookmark
       *[other] { $bookmarks } new bookmarks
    }
library-import-done-history =
    { $history ->
        [one] 1 history item
       *[other] { $history } history items
    }
library-import-done-both =
    { $bookmarks ->
        [one] 1 new bookmark
       *[other] { $bookmarks } new bookmarks
    }, { $history ->
        [one] 1 history item
       *[other] { $history } history items
    }
library-import-failed = Couldn’t import
library-import-error-permission = macOS did not allow reading { $browser }’s data. Allow noctis in System Settings > Privacy & Security > Full Disk Access, then try again.
library-import-error-not-found = { $browser }’s data was not found.
library-import-error-format = The format of { $browser }’s data could not be read.
library-import-error-read = { $browser }’s data could not be read ({ $error }).
library-import-error-database = { $browser }’s database could not be read ({ $error }).
library-import-open-settings = Open System Settings
library-import-close = Close
