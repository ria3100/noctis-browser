recipes-heading = Rezepte
recipes-add = Rezept hinzufügen
recipes-add-description = Sichert eine Anfrage, einen Space und einen Agenten, damit du sie jederzeit erneut ausführen kannst. Rezepte können auch zu einer festen Zeit laufen (nur während noctis läuft). Du kannst auch eines über „Gespräch als Rezept sichern …“ im Menü „…“ der Agent-Spalte erstellen.
recipes-add-button = Hinzufügen …
recipes-run = Ausführen
recipes-run-ask = Ausführen …
recipes-edit = Bearbeiten …
recipes-delete = Löschen
recipes-delete-ask = Löschen …
recipes-delete-title = „{ $name }“ löschen?
recipes-delete-message = Geplante Ausführungen dieses Rezepts werden ebenfalls beendet.
recipes-space-removed = (Gelöschter Space)
recipes-summary = { $space } · { $agent }
recipes-summary-scheduled = { $space } · { $agent } · { $schedule }

recipes-schedule-never = Nie
recipes-schedule-daily = Täglich
recipes-schedule-weekly = Wöchentlich
recipes-schedule-every =
    { $hours ->
        [one] Stündlich
       *[other] Alle { $hours } Stunden
    }
recipes-schedule-daily-at = Täglich um { $time }
recipes-schedule-weekly-at = Jeden { $weekday } um { $time }
recipes-hour = { $hour } Uhr
recipes-minute = { $minute } Min.

recipes-add-title = Rezept hinzufügen
recipes-add-confirm = Hinzufügen
recipes-edit-title = Rezept bearbeiten
recipes-save = Sichern
recipes-from-conversation-title = Gespräch als Rezept sichern
recipes-cancel = Abbrechen
# {{name}} and {{name=default}} are syntax the user types; keep them as is.
recipes-editor-message = Schreibe {"{{"}name{"}}"} oder {"{{"}name=standard{"}}"} in die Anfrage, um beim Ausführen nach einem Wert gefragt zu werden (geplante Ausführungen verwenden den Standardwert). Wochentag und Uhrzeit gelten bei „Täglich“ oder „Wöchentlich“.
recipes-name-placeholder = Morgendliche Nachrichtenübersicht
recipes-prompt-placeholder = Finde 5 aktuelle Nachrichten von heute zum Thema {"{{"}thema=Rust{"}}"} und fasse die wichtigsten Punkte zusammen.
recipes-field-name = Name:
recipes-field-prompt = Anfrage:
recipes-field-space = Space:
recipes-field-agent = Agent:
recipes-field-schedule = Wiederholen:
recipes-field-weekday = Wochentag:
recipes-field-time = Uhrzeit:

recipes-variables-title = Rezept „{ $name }“ ausführen
recipes-variables-message = Gib die Werte ein, die in die Anfrage eingesetzt werden sollen.
recipes-variable-label = { $name }:

recipes-notification-title = Rezept „{ $name }“
recipes-notification-approval = Wartet auf deine Bestätigung einer Aktion. Klicke, um das Gespräch zu öffnen.
recipes-notification-unconfirmed = Abgebrochen, weil die Aktion nicht innerhalb einer Stunde bestätigt wurde. Klicke, um das Gespräch zu öffnen.
recipes-notification-finished = Rezept „{ $name }“ abgeschlossen
recipes-notification-open = Klicke, um das Gespräch zu öffnen.

recipes-menu-none = Keine Rezepte
recipes-menu-manage = Rezepte verwalten …
recipes-run-failed = Das Rezept kann nicht ausgeführt werden
recipes-run-failed-message = Der Space des Rezepts wurde nicht gefunden oder der Agent konnte nicht gestartet werden.
