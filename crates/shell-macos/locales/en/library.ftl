library-history = History
library-bookmarks = Bookmarks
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
library-clear-last-hour = The Last Hour
library-clear-today = Today
library-clear-today-yesterday = Today and Yesterday

library-import-title = Import from Another Browser
library-import-message = Adds bookmarks and history (URLs already there are skipped, and folders are flattened). You don’t need to quit the other browser.
library-import-confirm = Import
library-import-field-browser = Browser:
library-import-field-items = Import:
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
library-import-error-permission = macOS did not allow reading { $browser }’s data. Allow Noctis in System Settings > Privacy & Security > Full Disk Access, then try again.
library-import-error-not-found = { $browser }’s data was not found.
library-import-error-format = The format of { $browser }’s data could not be read.
library-import-error-read = { $browser }’s data could not be read ({ $error }).
library-import-error-database = { $browser }’s database could not be read ({ $error }).
library-import-open-settings = Open System Settings
library-import-close = Close
library-period-today = Today
library-period-yesterday = Yesterday
library-period-week = Last 7 Days
library-period-all = All History
library-group-by-site = Group by Site
# A site heading when history is grouped by site; count is the number of pages.
library-site-group = { $site } ({ $count })
library-delete-site-history = Delete All History for This Site…
library-delete-site-title = Delete all history for { $site }?
library-delete-site-message = Every page visited on this site and its subdomains will be removed from history. This can’t be undone.
library-delete-site = Delete
library-history-in-profile = History ({ $profile })
library-bookmarks-in-profile = Bookmarks ({ $profile })
library-import-message-profiles = Adds bookmarks and history to the chosen profile (URLs already there are skipped, and folders are flattened). You don’t need to quit the other browser.
library-import-field-profile = Profile:
