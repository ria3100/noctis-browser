agent-external = Externer Agent
agent-cancel = Abbrechen
agent-list-separator = {", "}
agent-not-found = { $agent } ({ $program }) wurde nicht gefunden. Installiere es, melde dich an und sende dann erneut.
agent-summarize-prompt = Fasse diese Seite auf Deutsch zusammen.

agent-chat-picker = Agent
agent-chat-new = Neuer Agent
agent-chat-more = Mehr
agent-chat-hidden-tabs = Ausgeblendete Tabs
agent-chat-hidden-tabs-header = { $count ->
        [one] 1 ausgeblendeter Tab
       *[other] { $count } ausgeblendete Tabs
    }
agent-chat-show-hidden-tab = In der Seitenleiste anzeigen
agent-chat-width = Breite des Agenten
agent-chat-message = Nachricht
agent-chat-message-placeholder = Nachricht
agent-chat-external-placeholder = Anweisungen über den externen Agenten geben
agent-chat-send = Senden
agent-chat-send-tooltip = Senden (Eingabetaste)
agent-chat-stop = Stoppen
agent-chat-attach = Tab anhängen
agent-chat-attach-none = Keine Tabs zum Anhängen
agent-chat-detach = Anhang entfernen
agent-chat-detach-tooltip = { $title } (zum Entfernen klicken)
agent-chat-compare-header = Tab zum Vergleich mit dem aktuellen Tab
agent-chat-compare-none = Keine Tabs zum Vergleichen
agent-chat-external-session = Verbindung mit externem Agenten
agent-chat-connect-external = Mit externem Agenten verbinden …
agent-chat-subtitle-model = { $agent } · { $model }
agent-chat-copy-command = Verbindungsbefehl kopieren (Claude Code)
agent-chat-copy-config = Verbindungseinstellungen kopieren (MCP-JSON)
agent-chat-model = Modell
agent-chat-effort = Denkaufwand
agent-chat-effort-low = Niedrig
agent-chat-effort-medium = Mittel
agent-chat-effort-high = Hoch
agent-chat-default-choice = Standard
agent-chat-delegate = Browser von Haiku bedienen lassen
agent-chat-delegate-tooltip = Das Gespräch bleibt beim gewählten Modell; Aktionen auf Seiten übernimmt ein Haiku-Subagent
agent-chat-save-recipe = Gespräch als Rezept sichern …
agent-chat-auto-approve = Seitenaktionen ohne Bestätigung ausführen
agent-chat-clear = Gespräch löschen (/clear)
agent-chat-delete = Agent löschen
agent-chat-external-intro =
    Ermöglicht einem Agenten außerhalb von Noctis (etwa der Claude Code CLI), die Tabs in „{ $space }“ zu lesen und zu bedienen. Andere Spaces bleiben unberührt.

    Kopiere den Verbindungsbefehl oder die Einstellungen über „…“ oben rechts und führe ihn im Terminal aus oder füge sie in die Einstellungen deines MCP-Clients ein. Der Agent kann sich nur verbinden, solange Noctis geöffnet ist. Bestätigungen und das Protokoll der Aktionen erscheinen in diesem Agenten. Lösche diesen Agenten, um die Verbindung zu beenden.
agent-chat-intro = { $agent } kann die Tabs in „{ $space }“ lesen und bedienen. Andere Spaces bleiben unberührt.
agent-chat-start = Sende eine Nachricht, um in diesem Space einen Claude Code-Agenten zu starten. Mit der Taste oben rechts kannst du auch einen anderen Agenten wählen.
agent-chat-typing = Warten auf Antwort
agent-chat-prompt-settings = Schnellanfragen bearbeiten

agent-notice-denied = Noctis hat { $tool } abgelehnt (Aktionen außerhalb des Browsers sind nicht erlaubt)
agent-notice-interrupted = Der Agent wurde gestoppt, weil du einen Tab benutzt hast, den er gerade bedient hat. Sende eine Nachricht, um fortzufahren.

agent-approval-once = { $agent } möchte Folgendes tun. Prüfe es, bevor du es erlaubst.
agent-approval-reason-label = Grund
agent-approval-site = { $agent } möchte auf dieser Website „{ $action }“ verwenden
# Subject of the confirmations above when the agent's name is unknown.
agent-name-unknown = Der Agent
agent-approval-allow-once = Einmal erlauben
agent-approval-allow-site = Auf dieser Website erlauben
agent-approval-read-in-column = In der Agent-Spalte lesen
agent-approval-allowed-once = Erlaubt (nur dieses Mal)
agent-approval-allowed-site = Erlaubt (in den Website-Berechtigungen widerrufbar)
agent-approval-deny = Nicht erlauben
agent-approval-denied = Nicht erlaubt
agent-approval-show-tab = Tab anzeigen

agent-risk-password-input = Eingabe in ein Passwortfeld
agent-risk-card-input = Eingabe von Kartendaten
agent-risk-password-form = Senden eines Formulars mit Passwort
agent-risk-card-form = Senden eines Formulars mit Kartendaten
agent-risk-form = Senden des Formulars „{ $label }“ (möglicherweise nicht rückgängig zu machen, etwa ein Kauf oder eine Löschung)
agent-risk-button = Drücken von „{ $label }“ (möglicherweise nicht rückgängig zu machen, etwa ein Kauf oder eine Löschung)
agent-risk-frame = Klicken oder Drücken der Eingabetaste in einem eingebetteten Frame, dessen Inhalt nicht geprüft werden konnte
agent-risk-fetch = Senden einer { $method }-Anfrage mit Cookies ({ $url })
agent-risk-fetch-body = { $length ->
        [one] Inhalt (1 Zeichen):
       *[other] Inhalt ({ $length } Zeichen):
    }
agent-risk-fetch-headers = { $count ->
        [one] Vom Agenten hinzugefügter Header:
       *[other] Vom Agenten hinzugefügte Header ({ $count }):
    }
agent-risk-fetch-redirect = Folgen einer Weiterleitung dieser Anfrage, deren Ziel vorher nicht bekannt ist
agent-risk-upload = Übergabe von Dateien aus dem Arbeitsordner an die Seite ({ $files })
agent-risk-recipient = Empfänger: { $origin }
agent-risk-in-frame = In einem Frame von { $frame }, eingebettet in { $page }
agent-risk-devtools = Ausführen des Webinformationen-Befehls { $method } (kann Cookies und gespeicherte Daten lesen und schreiben, Skripte ausführen oder Anfragen abfangen)
agent-risk-devtools-params = { $length ->
        [one] Parameter (1 Zeichen):
       *[other] Parameter ({ $length } Zeichen):
    }
agent-risk-script = Ausführen eines Skripts, das Cookies und gespeicherte Daten lesen, mit anderen Websites kommunizieren oder auf Tasten klicken und Formulare senden kann
agent-risk-script-first = Ausführen eines Skripts auf { $site } (wenn du es erlaubst, kann diese Unterhaltung weitere Skripte auf dieser Website ohne Nachfrage ausführen, außer solchen, die immer bestätigt werden)
agent-risk-dialog-confirm = Bestätigen der Frage der Seite „{ $message }“ mit OK
agent-risk-dialog-prompt = Eingeben von „{ $text }“ in die Abfrage der Seite „{ $message }“ und Bestätigen mit OK
agent-risk-script-code = { $length ->
        [one] Skript (1 Zeichen):
       *[other] Skript ({ $length } Zeichen):
    }
agent-risk-network-mock = Ändern der Anfragen oder Antworten von URLs, die { $url } entsprechen (gilt für jede Website, die der Tab aufruft)
agent-risk-mock-only-method = Nur { $method }-Anfragen
agent-risk-mock-only-body = Nur Anfragen, deren Inhalt { $pattern } entspricht
agent-risk-mock-response-stage = Nach der Antwort des Servers, die echte Antwort wird ersetzt
agent-risk-mock-fail = Scheitern lassen mit einem Netzwerkfehler ({ $error })
agent-risk-mock-status = Antworten mit Status { $status }
agent-risk-mock-content-type = Inhaltstyp: { $kind }
agent-risk-mock-response-headers = Antwort-Header:
agent-risk-mock-response-body = Antwortinhalt (die Seite erhält ihn, als käme er von der Website):
agent-risk-mock-file = Beantworten mit dem Inhalt von { $path } aus dem Arbeitsordner, den die Seite erhält
agent-risk-mock-redirect = Stattdessen Senden an { $url }
agent-risk-mock-method = Ändern der Methode in { $method }
agent-risk-mock-headers = Setzen dieser Anfrage-Header:
agent-risk-mock-body = Ersetzen des Anfrageinhalts durch:
agent-risk-extra-headers = Hinzufügen dieser Header zu jeder Anfrage auf jeder Website, die der Tab aufruft, bis sie entfernt werden:
agent-upload-screenshot = das letzte Bildschirmfoto, von „{ $title }“ ({ $url })
agent-risk-upload-screenshot = Übergabe von { $source } an die Seite als { $name }
agent-risk-init-script = Ausführen dieses Skripts vor den Skripts der Seite auf jeder Seite und jeder Website, die der Tab ab jetzt öffnet, bis es entfernt wird
agent-risk-text-replace = Ersetzen von Text auf dieser Seite und auf jeder Seite, die der Tab ab jetzt öffnet, bis es beendet wird:
agent-risk-text-replace-pair = „{ $from }“ → „{ $to }“
agent-risk-file-page = Aktion in einer Datei auf diesem Mac ({ $url }), für die keine Website-Berechtigungen gelten
agent-risk-file-read = Lesen einer Datei auf diesem Mac ({ $url }), für die keine Website-Berechtigungen gelten
agent-risk-file-frames =
    { $count ->
        [one] Umfasst auch eine Datei, die in einem Frame dieser Seite angezeigt wird:
       *[other] Umfasst auch { $count } Dateien, die in Frames dieser Seite angezeigt werden:
    }
agent-risk-frames-unchecked = Nicht alle Frames dieser Seite konnten geprüft werden, daher kann sie auch andere Dateien anzeigen
agent-risk-unknown-page = Aktion auf einer Seite ohne Website ({ $url }), für die keine Website-Berechtigungen gelten
agent-risk-cookies-read = Cookies von { $site } lesen (einschließlich Anmelde-Cookies)
agent-risk-cookies-change = Cookies von { $site } ändern
agent-risk-heap-snapshot = Einen Speicher-Snapshot der Seite im Arbeitsordner sichern (er kann Daten der Seite enthalten)

agent-tool-list-tabs = Tabs auflisten
agent-tool-page-snapshot = Seitenstruktur lesen
agent-tool-page-text = Seitentext lesen
agent-tool-page-selection = Ausgewählten Text lesen
agent-tool-page-screenshot = Bildschirmfoto aufnehmen
agent-tool-search-history = Verlauf durchsuchen
agent-tool-list-bookmarks = Lesezeichen ansehen
agent-tool-click = Klicken
agent-tool-type = Tippen
agent-tool-press-key = Taste drücken
agent-tool-select-option = Auswählen
agent-tool-scroll = Scrollen
agent-tool-wait-for = Warten
agent-tool-navigate = Seite öffnen
agent-tool-back = Zurück
agent-tool-forward = Vorwärts
agent-tool-reload = Neu laden
agent-tool-open-tab = Tab öffnen
agent-tool-close-tab = Tab schließen
agent-tool-fetch = Anfrage an die Website senden
agent-tool-upload-file = Datei übergeben
agent-tool-batch = Mehrere Aktionen ausführen
agent-tool-devtools-command = Webinformationen-Befehl
agent-tool-network-mock = Netzwerkanfragen simulieren
agent-tool-har-export = Netzwerkverkehr als HAR sichern
agent-tool-emulate = Gerät emulieren
agent-tool-hover = Mit dem Zeiger darüberfahren
agent-tool-drag = Ziehen
agent-tool-upload-image = Bild übergeben
agent-tool-network-response = Netzwerkdetails lesen
agent-tool-devtools-events = Webinformationen-Ereignisse lesen
agent-tool-performance = Leistung messen
agent-tool-cookies = Cookies verwenden
agent-tool-run = Programm ausführen
agent-tool-flow-start = Ablaufaufzeichnung starten
agent-tool-flow-save = Ablauf sichern
agent-tool-flow-list = Abläufe ansehen
agent-tool-flow-run = Ablauf ausführen
agent-tool-gif-creator = GIF aufnehmen
agent-tool-browser-config = Browsereinstellungen ansehen
agent-tool-delegate = Von Haiku bedienen lassen

agent-prompts = Schnellanfragen
agent-prompts-row-description = { $text } ({ $target }, { $delivery })
agent-prompts-add = Anfrage hinzufügen
agent-prompts-add-description = Wähle einen Namen, die Anfrage, die mitzugebenden Tabs und die Art des Sendens, dann wird eine Taste hinzugefügt.
agent-prompts-add-button = Hinzufügen …
agent-prompts-move-up = Nach oben
agent-prompts-move-down = Nach unten
agent-prompts-edit-button = Bearbeiten …
agent-prompts-delete = Löschen
agent-prompts-delete-ask = Löschen …
agent-prompts-delete-title = „{ $name }“ löschen?
agent-prompts-delete-message = Die Taste wird aus der Agent-Spalte entfernt.
agent-prompts-add-title = Anfrage hinzufügen
agent-prompts-add-confirm = Hinzufügen
agent-prompts-edit-title = Anfrage bearbeiten
agent-prompts-save = Sichern
agent-prompts-editor-message = Ein Klick auf die Taste übergibt die Anfrage zusammen mit den Ziel-Tabs an den Agenten.
agent-prompts-name-label = Name:
agent-prompts-text-label = Anfrage:
agent-prompts-target-label = Tabs:
agent-prompts-delivery-label = Aktion:
agent-prompts-name-placeholder = Tabs vergleichen
agent-prompts-text-placeholder = Vergleiche die beiden angehängten Seiten und fasse die Unterschiede in einer Tabelle zusammen.

agent-prompt-target-page = Aktuelle Seite
agent-prompt-target-page-and-other = Aktuelle Seite und ein weiterer Tab
agent-prompt-target-space-tabs = Alle Tabs im Space
agent-prompt-target-none = Keine
agent-prompt-delivery-send = Sofort senden
agent-prompt-delivery-insert = In Nachrichtenfeld einfügen

# Default quick prompts, created in the UI language. The texts ask for the answer in this language.
agent-prompt-default-summarize-name = Seite zusammenfassen
agent-prompt-default-summarize-text = Fasse die wichtigsten Punkte dieser Seite in 3 bis 5 Zeilen zusammen. Schreibe die Zusammenfassung auf Deutsch, auch wenn die Seite nicht auf Deutsch ist.
agent-prompt-default-explain-name = Einfach erklären
agent-prompt-default-explain-text = Erkläre den Inhalt dieser Seite auf Deutsch so, dass ihn auch jemand ohne Vorwissen versteht, und erläutere dabei alle Fachbegriffe.
agent-prompt-default-compare-name = Tabs vergleichen
agent-prompt-default-compare-text = Vergleiche die beiden angehängten Seiten und fasse Gemeinsamkeiten und Unterschiede auf Deutsch in einer Tabelle zusammen.

agent-clients = Externe Agenten
agent-clients-allow-connections = Agent-Verbindungen erlauben
agent-clients-allow-connections-description = Wenn deaktiviert, können externe Agenten keine Verbindung herstellen: Agenten im Terminal, unten registrierte Programme und solche mit kopierten Verbindungseinstellungen. Agenten in der Agent-Spalte sind nicht betroffen.
agent-clients-allow-connections-note = Wenn deaktiviert, können externe Agenten keine Verbindung herstellen. Agenten in der Agent-Spalte sind nicht betroffen.
agent-clients-default-space = Space für externe Agenten
agent-clients-default-space-description = Externe Agenten verbinden sich mit diesem Space, sofern ihre Umgebung keinen anderen angibt (siehe unten). Solange keiner gewählt ist, kannst du ihn bei der ersten Verbindung wählen oder einen Space für Agenten erstellen. Du wirst pro Programm und Space einmal um Erlaubnis gefragt.
agent-clients-connect-space = Space pro Projekt
agent-clients-connect-space-description = Um ein Projekt mit einem anderen Space zu verbinden, gib ihn in der Umgebung des Agenten an.
agent-clients-create-on-connect = { $space } – beim Verbinden erstellt
agent-clients-registered = Registriert in { $file }.
agent-clients-registered-status = Registriert
agent-clients-unregister = Registrierung aufheben
agent-clients-registered-elsewhere = In { $file } ist ein Noctis an einem anderen Ort registriert.
agent-clients-reregister = Neu registrieren …
agent-clients-not-registered = Registriert Noctis in { $file }.
agent-clients-register = Registrieren …
agent-clients-test-build = In einer Testversion nicht verfügbar, damit die Einstellungen deiner Agenten unverändert bleiben.
agent-clients-unknown-space = Unbekannter Space
agent-clients-approved = { $name } ({ $space })
agent-clients-revoke = Widerrufen …
agent-clients-change-failed = Die Einstellungen von { $client } konnten nicht geändert werden
agent-clients-registered-title = Noctis wurde in { $client } registriert
agent-clients-registered-message = Starte { $client } neu, um es zu verwenden: Bereits laufende Sitzungen laden neu hinzugefügte MCP-Server nicht. Bei der ersten Verbindung wirst du gefragt, ob du sie erlaubst und mit welchem Space verbunden werden soll.
agent-clients-revoke-title = Verbindungserlaubnis für „{ $name }“ widerrufen?
agent-clients-revoke-message = Eine bestehende Verbindung wird getrennt. Der Gesprächsverlauf bleibt erhalten. Bei der nächsten Verbindung wirst du erneut gefragt.
agent-clients-more = Mehr
agent-clients-show-content = Hinzugefügten Inhalt anzeigen …
agent-clients-show-in-finder = Im Finder zeigen
agent-clients-confirm-title = Noctis in { $client } registrieren?
agent-clients-confirm-command = Noctis führt diesen Befehl aus:
agent-clients-confirm-file = Dies wird zu { $file } hinzugefügt:
agent-clients-content-title = Zu { $client } hinzugefügt
agent-clients-copy = Kopieren
agent-clients-close = Schließen
agent-clients-manual-command = Führe diesen Befehl im Terminal aus und starte { $client } dann neu.
agent-clients-manual-file = Füge dies von Hand zu { $file } hinzu (zum Beispiel im vorhandenen Einstellungsobjekt) und starte { $client } dann neu.

agent-client-connect-title = „{ $name }“ möchte sich mit Noctis verbinden
agent-client-connect-message =
    { $path }

    Wenn du dies erlaubst, kann der Agent die Tabs im Space „{ $space }“ lesen und bedienen (Bestätigungen für Aktionen erscheinen weiterhin in der Agent-Spalte).
agent-client-connect-choose-message =
    { $path }

    Wenn du dies erlaubst, kann der Agent die Tabs im gewählten Space lesen und bedienen (Bestätigungen für Aktionen erscheinen weiterhin in der Agent-Spalte).
agent-client-use-space = „{ $space }“ verwenden
agent-client-create-space = Space für Agenten erstellen ({ $space })
agent-client-create-space-note = Trennt sie von deinen eigenen Tabs. Anmeldungen werden mit den anderen Spaces desselben Profils geteilt.
agent-client-space-failed-title = „{ $name }“ wurde nicht verbunden
agent-client-space-failed-message = Der Space für die Verbindung konnte nicht erstellt oder gesichert werden. Verbinde dich erneut, um noch einmal zu wählen.
agent-client-changed-message = Während der Auswahl haben sich das Programm oder die Spaces geändert. Verbinde dich erneut, um noch einmal zu wählen.
agent-client-create-connect-message =
    { $path }

    Dadurch wird in „{ $profile }“ ein Space für Agenten ({ $space }) erstellt und verbunden. Wenn du dies erlaubst, kann der Agent die Tabs in diesem Space lesen und bedienen (Bestätigungen für Aktionen erscheinen weiterhin in der Agent-Spalte). Anmeldungen werden mit den anderen Spaces von „{ $profile }“ geteilt.
agent-client-create-allow = Erstellen und erlauben
agent-client-allow = Erlauben
agent-client-deny = Nicht erlauben
agent-client-bridge-missing = noctis-agent wurde nicht gefunden
agent-client-claude-missing = Der Befehl „claude“ wurde nicht gefunden (installiere Claude Code)
agent-client-home-missing = HOME ist nicht gesetzt
agent-client-unreadable = { $file } konnte nicht gelesen werden (nicht geändert)

agent-translate-no-translation = Die Antwort enthält keine Übersetzung
agent-translate-unreadable = Die Antwort konnte nicht gelesen werden
agent-translate-program-missing = { $program } wurde nicht gefunden
agent-translate-launch-failed = { $program } konnte nicht gestartet werden: { $error }
agent-translate-failed = { $program } ist fehlgeschlagen: { $error }

agent-assistant-device-not-eligible = Apple Intelligence ist auf diesem Mac nicht verfügbar.
agent-assistant-not-enabled = Apple Intelligence ist deaktiviert. Aktiviere es in den Systemeinstellungen unter „Apple Intelligence & Siri“.
agent-assistant-not-ready = Apple Intelligence wird vorbereitet. Versuche es später erneut.
agent-assistant-unavailable = Apple Intelligence ist nicht verfügbar.

agent-explain-working = Wird erklärt …
agent-explain-continue = Mit Agent fortfahren
agent-explain-unavailable =
    { $reason }
    Mit „Mit Agent fortfahren“ kannst du den Agenten rechts um eine Erklärung bitten.
agent-explain-failed = Erklärung nicht möglich. { $error }
# Replaces list markers in the explanation; include a trailing space if the language uses one.
agent-explain-bullet = •{" "}
agent-explain-chat-prompt =
    Erkläre den folgenden Teil dieser Seite auf Deutsch.

    { $quote }
