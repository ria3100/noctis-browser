library-history = Cronologia
library-bookmarks = Preferiti
library-history-in-space = Cronologia ({ $space })
library-bookmarks-in-space = Preferiti ({ $space })
library-search-history = Cerca nella cronologia
library-search-bookmarks = Cerca nei preferiti
library-column-title = Titolo
library-column-url = URL
library-column-time = Data
library-column-name = Nome
library-open-in-new-tab = Apri in un nuovo pannello
library-copy-url = Copia URL
library-delete-from-history = Elimina dalla cronologia
library-rename-row = Rinomina…
library-delete-from-bookmarks = Elimina dai preferiti
library-cancel = Annulla

library-rename-bookmark = Rinomina preferito
library-rename = Rinomina

library-clear-history = Cancella cronologia…
library-clear-history-title = Cancellare la cronologia?
library-clear-history-message = Rimuove dalla cronologia le pagine visitate nel periodo scelto.
library-clear-last-hour = Ultima ora
library-clear-today = Oggi
library-clear-today-yesterday = Oggi e ieri
library-clear-all = Tutta la cronologia
library-clear = Cancella

library-downloads = Download
library-downloads-clear = Cancella
library-downloads-clear-tooltip = Rimuove dall’elenco i download completati (i file restano)
# File name used when a download has no name of its own.
library-download-default-name = download
library-download-progress = { $completed } di { $total }
library-download-cancel = Interrompi
library-download-show-in-finder = Mostra nel Finder
library-download-failed = Non riuscito
library-download-cancelled = Interrotto

library-import-title = Importa da un altro browser
library-import-message = Aggiunge preferiti e cronologia allo spazio scelto (gli URL già presenti vengono saltati e le cartelle appiattite). Non è necessario chiudere l’altro browser.
library-import-confirm = Importa
library-import-field-browser = Browser:
library-import-field-items = Importa:
library-import-field-space = Spazio:
library-import-none = Nessun browser da cui importare
library-import-none-message = Non sono stati trovati dati di Safari, browser basati su Chromium (Chrome, Arc, Brave, Edge, Vivaldi, Opera) o browser basati su Firefox (Firefox, Zen).
library-import-browser-profile = { $browser } ({ $profile })
library-import-done = Importazione da { $browser } completata
library-import-done-bookmarks =
    { $bookmarks ->
        [one] 1 nuovo preferito
       *[other] { $bookmarks } nuovi preferiti
    }
library-import-done-history =
    { $history ->
        [one] 1 elemento della cronologia
       *[other] { $history } elementi della cronologia
    }
library-import-done-both =
    { $bookmarks ->
        [one] 1 nuovo preferito
       *[other] { $bookmarks } nuovi preferiti
    }, { $history ->
        [one] 1 elemento della cronologia
       *[other] { $history } elementi della cronologia
    }
library-import-failed = Impossibile importare
library-import-error-permission = macOS non ha consentito la lettura dei dati di { $browser }. Attiva noctis in Impostazioni di Sistema > Privacy e sicurezza > Accesso completo al disco, poi riprova.
library-import-error-not-found = I dati di { $browser } non sono stati trovati.
library-import-error-format = Impossibile leggere il formato dei dati di { $browser }.
library-import-error-read = Impossibile leggere i dati di { $browser } ({ $error }).
library-import-error-database = Impossibile leggere il database di { $browser } ({ $error }).
library-import-open-settings = Apri Impostazioni di Sistema
library-import-close = Chiudi
