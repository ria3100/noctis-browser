library-history = Verlauf
library-bookmarks = Lesezeichen
library-history-in-space = Verlauf ({ $space })
library-bookmarks-in-space = Lesezeichen ({ $space })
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
library-clear-history-title = Verlauf löschen?
library-clear-history-message = Entfernt die im gewählten Zeitraum besuchten Seiten aus deinem Verlauf.
library-clear-last-hour = Letzte Stunde
library-clear-today = Heute
library-clear-today-yesterday = Heute und gestern
library-clear-all = Gesamter Verlauf
library-clear = Löschen

library-downloads = Downloads
library-downloads-clear = Entfernen
library-downloads-clear-tooltip = Entfernt abgeschlossene Downloads aus der Liste (die Dateien bleiben erhalten)
# File name used when a download has no name of its own.
library-download-default-name = Download
library-download-progress = { $completed } von { $total }
library-download-cancel = Stoppen
library-download-show-in-finder = Im Finder zeigen
library-download-failed = Fehlgeschlagen
library-download-cancelled = Gestoppt

library-import-title = Aus anderem Browser importieren
library-import-message = Fügt Lesezeichen und Verlauf zum gewählten Space hinzu (bereits vorhandene URLs werden übersprungen, Ordner werden aufgelöst). Der andere Browser muss nicht beendet werden.
library-import-confirm = Importieren
library-import-field-browser = Browser:
library-import-field-items = Importieren:
library-import-field-space = Space:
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
library-import-error-permission = macOS hat das Lesen der Daten von { $browser } nicht erlaubt. Erlaube noctis in „Systemeinstellungen“ > „Datenschutz & Sicherheit“ > „Festplattenvollzugriff“ und versuche es erneut.
library-import-error-not-found = Die Daten von { $browser } wurden nicht gefunden.
library-import-error-format = Das Format der Daten von { $browser } konnte nicht gelesen werden.
library-import-error-read = Die Daten von { $browser } konnten nicht gelesen werden ({ $error }).
library-import-error-database = Die Datenbank von { $browser } konnte nicht gelesen werden ({ $error }).
library-import-open-settings = Systemeinstellungen öffnen
library-import-close = Schließen
