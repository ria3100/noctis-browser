recipes-heading = Ricette
recipes-add = Aggiungi una ricetta
recipes-add-description = Salva una richiesta, uno spazio e un agente per eseguirli di nuovo in qualsiasi momento. Le ricette possono anche essere eseguite a un orario prestabilito (solo mentre noctis è in esecuzione). Puoi crearne una anche con “Crea ricetta dalla conversazione…” nel menu “…” della colonna dell’agente.
recipes-add-button = Aggiungi…
recipes-run = Esegui
recipes-run-ask = Esegui…
recipes-edit = Modifica…
recipes-delete = Elimina
recipes-delete-ask = Elimina…
recipes-delete-title = Eliminare “{ $name }”?
recipes-delete-message = Si interrompono anche le esecuzioni pianificate di questa ricetta.
recipes-space-removed = (Spazio eliminato)
recipes-summary = { $space } · { $agent }
recipes-summary-scheduled = { $space } · { $agent } · { $schedule }

recipes-schedule-never = Mai
recipes-schedule-daily = Ogni giorno
recipes-schedule-weekly = Ogni settimana
recipes-schedule-every =
    { $hours ->
        [one] Ogni ora
       *[other] Ogni { $hours } ore
    }
recipes-schedule-daily-at = Ogni giorno alle { $time }
recipes-schedule-weekly-at = Ogni { $weekday } alle { $time }
recipes-hour = { $hour } h
recipes-minute = { $minute } min

recipes-add-title = Aggiungi ricetta
recipes-add-confirm = Aggiungi
recipes-edit-title = Modifica ricetta
recipes-save = Salva
recipes-from-conversation-title = Salva conversazione come ricetta
recipes-cancel = Annulla
# {{name}} and {{name=default}} are syntax the user types; keep them as is.
recipes-editor-message = Scrivi {"{{"}nome{"}}"} o {"{{"}nome=predefinito{"}}"} nella richiesta per inserire un valore quando la ricetta viene eseguita (le esecuzioni pianificate usano il valore predefinito). Giorno e orario vengono usati quando la ripetizione è Ogni giorno o Ogni settimana.
recipes-name-placeholder = Riepilogo notizie del mattino
recipes-prompt-placeholder = Trova 5 notizie di oggi su {"{{"}argomento=Rust{"}}"} e riassumi i punti chiave in italiano.
recipes-field-name = Nome:
recipes-field-prompt = Richiesta:
recipes-field-space = Spazio:
recipes-field-agent = Agente:
recipes-field-schedule = Ripeti:
recipes-field-weekday = Giorno:
recipes-field-time = Orario:

recipes-variables-title = Esegui ricetta “{ $name }”
recipes-variables-message = Inserisci i valori da usare nella richiesta.
recipes-variable-label = { $name }:

recipes-notification-title = Ricetta “{ $name }”
recipes-notification-approval = In attesa che tu approvi un’azione. Fai clic per aprire la conversazione.
recipes-notification-unconfirmed = Interrotto perché l’azione non è stata confermata entro un’ora. Fai clic per aprire la conversazione.
recipes-notification-finished = Ricetta “{ $name }” completata
recipes-notification-open = Fai clic per aprire la conversazione.

recipes-menu-none = Nessuna ricetta
recipes-menu-manage = Gestisci ricette…
recipes-run-failed = Impossibile eseguire la ricetta
recipes-run-failed-message = Lo spazio della ricetta non è stato trovato oppure non è stato possibile avviare l’agente.
