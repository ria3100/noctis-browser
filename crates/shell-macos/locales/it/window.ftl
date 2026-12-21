window-toolbar-address = Indirizzo
window-toolbar-navigation = Mostra o nascondi pannelli, Indietro, Avanti, Ricarica
window-toggle-tabs = Mostra o nascondi pannelli
window-back = Indietro
window-forward = Avanti
window-reload = Ricarica
window-stop-loading = Interrompi caricamento
window-agent = Agente
window-agent-open = Apri l’agente
window-agent-close = Chiudi l’agente

window-new-tab = Nuovo pannello
window-new-tab-label = Nuovo pannello
window-new-window = Nuova finestra
window-history = Cronologia
window-bookmarks = Preferiti
window-downloads = Download
window-settings = Impostazioni…
window-responsive-design-mode = Modalità design responsivo
window-show-web-inspector = Mostra Inspector web
window-terminal = Terminale
window-more = Altro
window-zoom = Zoom
window-zoom-out = Riduci
window-zoom-in = Ingrandisci
window-full-screen = Tutto schermo

window-address-placeholder = Cerca o inserisci il nome del sito web
window-address-placeholder-private = Navigazione privata — Cerca o inserisci il nome del sito web
window-fill-password-help = Inserisci una password
window-fill-password-title = Inserisci la password per { $host }
window-fill-password-message = Fai clic sul campo del nome utente tenendo premuto il tasto Control e scegli Inserimento automatico › Password… per inserire una password salvata nell’app Password.
window-fill-password = Inserisci
window-fill-password-no-field = Questa pagina non ha campi password da compilare.
window-reader-mode = Modalità Reader
window-translate = Traduci
window-ad-blocking = Blocco pubblicità
window-add-bookmark = Aggiungi ai preferiti
window-secure-connection = Connessione sicura
window-translate-page = Traduci pagina
window-translating = Traduzione in corso (fai clic per mostrare l’originale)
window-show-original = Mostra originale
window-blocker-off = Blocco disattivato su { $domain } (fai clic per bloccare)
window-blocker-on = Blocco di pubblicità e tracker su { $domain } (fai clic per interrompere)
window-popups-blocked = Pop-up bloccati in questa pagina
window-popups-open = Apri { $url }
window-popups-always-allow = Consenti sempre i pop-up su { $site }

# Inserted as { $what } into the site permission prompt, e.g. "example.com wants to use your camera".
window-permission-camera = la fotocamera
window-permission-microphone = il microfono
window-permission-camera-and-microphone = la fotocamera e il microfono
window-permission-location = la tua posizione

# File name for a PDF export of a page without a title.
window-pdf-default-name = Pagina

window-open-link-in-new-tab = Apri link in un nuovo pannello
window-open-link-in-private-window = Apri link in una finestra privata
window-open-image-in-new-tab = Apri immagine in un nuovo pannello

window-find-placeholder = Trova nella pagina
window-find-previous = Trova precedente (⇧⌘G)
window-find-next = Trova successivo (⌘G)
window-find-close = Chiudi (Esc)

window-search = Cerca
window-palette-placeholder = Cerca pannelli, comandi, preferiti e cronologia
window-palette-open-hint = ↩ Nuovo pannello   ⇧↩ Questo pannello   ⌥↩ Split View   ⌘↩ Anteprima
window-palette-private = Privata
window-palette-tab = Pannello · { $space }
window-palette-search = Cerca “{ $query }” su { $engine }
window-palette-open = Apri { $url }
window-palette-ask =
    { $known ->
        [yes] Chiedi a { $agent } riguardo a questa pagina: { $query }
       *[no] Chiedi all’agente riguardo a questa pagina: { $query }
    }
window-palette-terminal = Esegui “{ $command }” in un nuovo terminale

window-new-tab-page-placeholder = Cerca con { $engine } o inserisci un URL
window-new-tab-page-add-shortcut = Aggiungi scorciatoia
window-new-tab-page-edit-shortcut = Modifica scorciatoia
window-new-tab-page-edit-shortcut-menu = Modifica scorciatoia…
window-new-tab-page-delete = Elimina
window-new-tab-page-done = Fine
window-new-tab-page-cancel = Annulla
window-new-tab-page-name = Nome

window-ai-summarize-page =
    { $known ->
        [yes] Riassumi questa pagina con { $agent }
       *[no] Riassumi questa pagina con l’agente
    }
window-ai-ask-about-page =
    { $known ->
        [yes] Chiedi a { $agent } riguardo a questa pagina
       *[no] Chiedi all’agente riguardo a questa pagina
    }
window-ai-explain-selection-inline = Spiega la selezione qui
window-ai-explain-selection =
    { $known ->
        [yes] Chiedi a { $agent } di spiegare la selezione
       *[no] Chiedi all’agente di spiegare la selezione
    }
# Sent to the agent as the user's message, followed by the quoted selection.
window-ai-explain-selection-prompt = Spiega in italiano la seguente parte di questa pagina.

window-peek-open-in-tab = Apri in un pannello
window-peek-close = Chiudi anteprima
window-peek-close-tooltip = Chiudi anteprima (Esc)
window-peek-link = Anteprima link

# Device name in the responsive design mode menu, e.g. "iPad Air 11-inch".
window-responsive-device-size = { $model } da { $inches }"
window-responsive-rotate = Ruota
window-responsive-scale = Scala schermo (devicePixelRatio)
window-responsive-iphone-user-agent = User agent iPhone
window-responsive-done = Fine
window-responsive-custom = Personalizzato

window-theme-system = Come il sistema
window-theme-light = Chiaro
window-theme-dark = Scuro
window-translation-engine-system = Traduzione di macOS (sul dispositivo)
window-translation-engine-claude = Claude Code
window-translation-engine-agy = Antigravity

window-split-divider = Larghezza Split View
window-split-view = Split View
window-split-stop = Esci da Split View
window-split-with-current = Split View con il pannello attuale
window-tab-reload = Ricarica
window-tab-duplicate = Duplica pannello
window-tab-copy-url = Copia URL
window-tab-add-bookmark = Aggiungi segnalibro
window-tab-remove-bookmark = Rimuovi segnalibro
window-sleep-tab = Sospendi pannello
window-close-tab = Chiudi pannello
window-agent-approval-title = Conferma dell’agente
window-agent-approval-site = { $agent } vuole “{ $action }” su { $site }
window-agent-approval-risk = { $agent } vuole fare questo: { $reason }
window-find-case-sensitive = Maiuscole/minuscole
window-copied-page-url = URL della pagina copiato
window-copied-markdown-link = Link Markdown copiato
screenshot-select-hint = Trascina per selezionare un’area. Premi Esc per annullare.
screenshot-saved = Istantanea copiata e salvata in { $folder }
screenshot-copied = Istantanea copiata
screenshot-failed = Impossibile scattare l’istantanea
# File name of a screenshot; date and time come as 2026-12-19 and 16.40.12.
screenshot-file-name = Istantanea { $date } alle { $time }
