library-history = Verlauf
library-bookmarks = Lesezeichen
library-search-history = Verlauf durchsuchen
library-search-bookmarks = Lesezeichen durchsuchen
library-column-title = Titel
library-column-url = URL
library-column-time = Datum
library-column-name = Name
library-open-in-new-tab = In neuem Tab öffnen
library-copy-url = URL kopieren
library-delete-from-history = Aus Verlauf löschen
library-rename-row = Umbenennen …
library-delete-from-bookmarks = Aus Lesezeichen löschen
library-cancel = Abbrechen

library-rename-bookmark = Lesezeichen umbenennen
library-rename = Umbenennen

library-clear-history = Verlauf löschen …
library-clear-last-hour = Letzte Stunde
library-clear-today = Heute
library-clear-today-yesterday = Heute und gestern

library-import-title = Aus anderem Browser importieren
library-import-message = Fügt Lesezeichen und Verlauf hinzu (bereits vorhandene URLs werden übersprungen, Ordner werden aufgelöst). Der andere Browser muss nicht beendet werden.
library-import-confirm = Importieren
library-import-field-browser = Browser:
library-import-field-items = Importieren:
library-import-none = Keine Browser zum Importieren
library-import-none-message = Es wurden keine Daten von Safari, Chromium-basierten Browsern (Chrome, Arc, Brave, Edge, Vivaldi, Opera) oder Firefox-basierten Browsern (Firefox, Zen) gefunden.
library-import-browser-profile = { $browser } ({ $profile })
library-import-done = Aus { $browser } importiert
library-import-done-bookmarks =
    { $bookmarks ->
        [one] 1 neues Lesezeichen
       *[other] { $bookmarks } neue Lesezeichen
    }
library-import-done-history =
    { $history ->
        [one] 1 Verlaufseintrag
       *[other] { $history } Verlaufseinträge
    }
library-import-done-both =
    { $bookmarks ->
        [one] 1 neues Lesezeichen
       *[other] { $bookmarks } neue Lesezeichen
    }, { $history ->
        [one] 1 Verlaufseintrag
       *[other] { $history } Verlaufseinträge
    }
library-import-failed = Import fehlgeschlagen
library-import-error-permission = macOS hat das Lesen der Daten von { $browser } nicht erlaubt. Erlaube Noctis in „Systemeinstellungen“ > „Datenschutz & Sicherheit“ > „Festplattenvollzugriff“ und versuche es erneut.
library-import-error-not-found = Die Daten von { $browser } wurden nicht gefunden.
library-import-error-format = Das Format der Daten von { $browser } konnte nicht gelesen werden.
library-import-error-read = Die Daten von { $browser } konnten nicht gelesen werden ({ $error }).
library-import-error-database = Die Datenbank von { $browser } konnte nicht gelesen werden ({ $error }).
library-import-open-settings = Systemeinstellungen öffnen
library-import-close = Schließen
library-period-today = Heute
library-period-yesterday = Gestern
library-period-week = Letzte 7 Tage
library-period-all = Gesamter Verlauf
library-group-by-site = Nach Website gruppieren
# A site heading when history is grouped by site; count is the number of pages.
library-site-group = { $site } ({ $count })
library-delete-site-history = Gesamten Verlauf dieser Website löschen …
library-delete-site-title = Gesamten Verlauf von { $site } löschen?
library-delete-site-message = Alle auf dieser Website und ihren Subdomains besuchten Seiten werden aus dem Verlauf entfernt. Dies kann nicht widerrufen werden.
library-delete-site = Löschen
library-history-in-profile = Verlauf ({ $profile })
library-bookmarks-in-profile = Lesezeichen ({ $profile })
library-import-message-profiles = Fügt Lesezeichen und Verlauf zum gewählten Profil hinzu (bereits vorhandene URLs werden übersprungen, Ordner werden aufgelöst). Der andere Browser muss nicht beendet werden.
library-import-field-profile = Profil:
