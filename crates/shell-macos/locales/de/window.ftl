window-toolbar-address = Adresse
window-toolbar-navigation = Tabs ein-/ausblenden, Zurück, Vorwärts, Neu laden
window-toggle-tabs = Tabs ein- oder ausblenden
window-back = Zurück
window-forward = Vorwärts
window-reload = Neu laden
window-stop-loading = Laden stoppen
window-agent = Agent
window-agent-open = Agent öffnen
window-agent-close = Agent schließen

window-new-tab = Neuer Tab
window-new-tab-label = Neuer Tab
window-new-window = Neues Fenster
window-history = Verlauf
window-bookmarks = Lesezeichen
window-downloads = Downloads
window-settings = Einstellungen …
window-responsive-design-mode = Responsive Design-Modus
window-show-web-inspector = Webinformationen einblenden
window-terminal = Terminal
window-more = Mehr
window-zoom = Zoom
window-zoom-out = Verkleinern
window-zoom-in = Vergrößern
window-full-screen = Vollbild

window-address-placeholder = Suchbegriff oder Websitenamen eingeben
window-address-placeholder-private = Privates Surfen – Suchbegriff oder Websitenamen eingeben
window-fill-password-help = Passwort einsetzen
window-fill-password-title = Passwort für { $host } einsetzen
window-fill-password-message = Klicke bei gedrückter Control-Taste auf das Feld für den Benutzernamen und wähle „Automatisch ausfüllen“ › „Passwörter …“, um ein in der App „Passwörter“ gesichertes Passwort einzusetzen.
window-fill-password = Einsetzen
window-fill-password-no-field = Diese Seite hat kein Passwortfeld zum Ausfüllen.
window-reader-mode = Reader
window-translate = Übersetzen
window-ad-blocking = Werbeblocker
window-add-bookmark = Lesezeichen hinzufügen
window-secure-connection = Sichere Verbindung
window-translate-page = Seite übersetzen
window-translating = Wird übersetzt (klicken für Original)
window-show-original = Original zeigen
window-blocker-off = Keine Blockierung auf { $domain } (zum Blockieren klicken)
window-blocker-on = Werbung und Tracker auf { $domain } werden blockiert (zum Deaktivieren klicken)
window-popups-blocked = Pop-ups auf dieser Seite blockiert
window-popups-open = { $url } öffnen
window-popups-always-allow = Pop-ups auf { $site } immer erlauben

# Inserted as { $what } into the site permission prompt, e.g. "example.com wants to use your camera".
window-permission-camera = deine Kamera
window-permission-microphone = dein Mikrofon
window-permission-camera-and-microphone = deine Kamera und dein Mikrofon
window-permission-location = deinen Standort

# File name for a PDF export of a page without a title.
window-pdf-default-name = Seite

window-open-link-in-new-tab = Link in neuem Tab öffnen
window-open-link-in-private-window = Link in privatem Fenster öffnen
window-open-image-in-new-tab = Bild in neuem Tab öffnen

window-find-placeholder = Auf Seite suchen
window-find-previous = Vorheriger Treffer (⇧⌘G)
window-find-next = Nächster Treffer (⌘G)
window-find-close = Schließen (Esc)

window-search = Suchen
window-palette-placeholder = Tabs, Befehle, Lesezeichen und Verlauf durchsuchen
window-palette-open-hint = ↩ Neuer Tab   ⇧↩ Dieser Tab   ⌥↩ Split View   ⌘↩ Vorschau
window-palette-private = Privat
window-palette-tab = Tab · { $space }
window-palette-search = Mit { $engine } nach „{ $query }“ suchen
window-palette-open = { $url } öffnen
window-palette-ask =
    { $known ->
        [yes] { $agent } zu dieser Seite fragen: { $query }
       *[no] Den Agenten zu dieser Seite fragen: { $query }
    }
window-palette-terminal = „{ $command }“ in einem neuen Terminal ausführen

window-new-tab-page-placeholder = Mit { $engine } suchen oder URL eingeben
window-new-tab-page-add-shortcut = Verknüpfung hinzufügen
window-new-tab-page-edit-shortcut = Verknüpfung bearbeiten
window-new-tab-page-edit-shortcut-menu = Verknüpfung bearbeiten …
window-new-tab-page-delete = Löschen
window-new-tab-page-done = Fertig
window-new-tab-page-cancel = Abbrechen
window-new-tab-page-name = Name

window-ai-summarize-page =
    { $known ->
        [yes] Seite mit { $agent } zusammenfassen
       *[no] Seite mit dem Agenten zusammenfassen
    }
window-ai-ask-about-page =
    { $known ->
        [yes] { $agent } zu dieser Seite fragen
       *[no] Den Agenten zu dieser Seite fragen
    }
window-ai-explain-selection-inline = Auswahl hier erklären
window-ai-explain-selection =
    { $known ->
        [yes] Auswahl von { $agent } erklären lassen
       *[no] Auswahl vom Agenten erklären lassen
    }
# Sent to the agent as the user's message, followed by the quoted selection.
window-ai-explain-selection-prompt = Erkläre den folgenden Teil dieser Seite auf Deutsch.

window-peek-open-in-tab = In Tab öffnen
window-peek-close = Vorschau schließen
window-peek-close-tooltip = Vorschau schließen (Esc)
window-peek-link = Linkvorschau

# Device name in the responsive design mode menu, e.g. "iPad Air 11-inch".
window-responsive-device-size = { $model } { $inches } Zoll
window-responsive-rotate = Drehen
window-responsive-scale = Bildschirmskalierung (devicePixelRatio)
window-responsive-iphone-user-agent = iPhone-User-Agent
window-responsive-done = Fertig
window-responsive-custom = Benutzerdefiniert

window-theme-system = Wie System
window-theme-light = Hell
window-theme-dark = Dunkel
window-translation-engine-system = macOS-Übersetzung (auf dem Gerät)
window-translation-engine-claude = Claude Code
window-translation-engine-agy = Antigravity

window-split-divider = Breite der Split View
window-split-view = Split View
window-split-stop = Split View beenden
window-split-with-current = Split View mit aktuellem Tab
window-tab-reload = Neu laden
window-tab-duplicate = Tab duplizieren
window-tab-copy-url = URL kopieren
window-tab-add-bookmark = Lesezeichen hinzufügen
window-tab-remove-bookmark = Lesezeichen entfernen
window-sleep-tab = Tab ruhen lassen
window-close-tab = Tab schließen
window-agent-approval-title = Bestätigung für den Agenten
window-agent-approval-site = { $agent } möchte auf { $site } „{ $action }“
window-agent-approval-risk = { $agent } möchte Folgendes tun: { $reason }
window-find-case-sensitive = Groß-/Kleinschreibung beachten
window-copied-page-url = Seiten-URL kopiert
window-copied-markdown-link = Markdown-Link kopiert
screenshot-select-hint = Zum Auswählen ziehen. Mit Esc abbrechen.
screenshot-saved = Bildschirmfoto kopiert und in „{ $folder }“ gesichert
screenshot-copied = Bildschirmfoto kopiert
screenshot-failed = Bildschirmfoto konnte nicht aufgenommen werden
# File name of a screenshot; date and time come as 2026-12-19 and 16.40.12.
screenshot-file-name = Bildschirmfoto { $date } um { $time }
