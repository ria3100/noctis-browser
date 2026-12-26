agent-external = Agente esterno
agent-cancel = Annulla
agent-list-separator = {", "}
agent-not-found = { $agent } ({ $program }) non è stato trovato. Installalo ed esegui l’accesso, poi invia di nuovo.
agent-summarize-prompt = Riassumi questa pagina. Rispondi in italiano.

agent-chat-picker = Agente
agent-chat-new = Nuovo agente
agent-chat-more = Altro
agent-chat-hidden-tabs = Pannelli nascosti
agent-chat-hidden-tabs-header = { $count ->
        [one] 1 pannello nascosto
       *[other] { $count } pannelli nascosti
    }
agent-chat-show-hidden-tab = Mostra nella barra laterale
agent-chat-width = Larghezza agente
agent-chat-message = Messaggio
agent-chat-message-placeholder = Messaggio
agent-chat-external-placeholder = Dai istruzioni dall’agente esterno
agent-chat-send = Invia
agent-chat-send-tooltip = Invia (Invio)
agent-chat-stop = Interrompi
agent-chat-attach = Allega pannello
agent-chat-attach-none = Nessun pannello da allegare
agent-chat-detach = Rimuovi allegato
agent-chat-detach-tooltip = { $title } (fai clic per rimuovere)
agent-chat-compare-header = Pannello da confrontare con quello attuale
agent-chat-compare-none = Nessun pannello da confrontare
agent-chat-external-session = Connessione agente esterno
agent-chat-connect-external = Connetti da agente esterno…
agent-chat-subtitle-model = { $agent } · { $model }
agent-chat-copy-command = Copia comando di connessione (Claude Code)
agent-chat-copy-config = Copia impostazioni di connessione (JSON MCP)
agent-chat-model = Modello
agent-chat-effort = Livello di ragionamento
agent-chat-effort-low = Basso
agent-chat-effort-medium = Medio
agent-chat-effort-high = Alto
agent-chat-default-choice = Predefinito
agent-chat-delegate = Lascia che Haiku usi il browser
agent-chat-delegate-tooltip = La conversazione resta sul modello scelto; le azioni sulla pagina passano a un subagente Haiku
agent-chat-save-recipe = Crea ricetta dalla conversazione…
agent-chat-auto-approve = Non chiedere conferma per le azioni sulla pagina
agent-chat-clear = Cancella conversazione (/clear)
agent-chat-delete = Elimina agente
agent-chat-external-intro =
    Consente a un agente eseguito fuori da Noctis (come la CLI di Claude Code) di leggere e usare i pannelli in “{ $space }”. Gli altri spazi non vengono toccati.

    Copia il comando o le impostazioni di connessione da “…” in alto a destra, poi eseguilo in Terminale o incollale nelle impostazioni del tuo client MCP. L’agente può connettersi solo mentre Noctis è aperto. Le conferme e il registro delle azioni appaiono in questo agente. Per interrompere la connessione, elimina questo agente.
agent-chat-intro = { $agent } può leggere e usare i pannelli in “{ $space }”. Gli altri spazi non vengono toccati.
agent-chat-start = Invia un messaggio per avviare un agente Claude Code in questo spazio. Puoi anche scegliere un agente con il pulsante in alto a destra.
agent-chat-typing = In attesa di risposta
agent-chat-prompt-settings = Modifica prompt rapidi

agent-notice-denied = Noctis ha rifiutato { $tool } (non sono consentite azioni fuori dal browser)
agent-notice-interrupted = L’agente è stato interrotto perché hai usato un pannello che stava utilizzando. Invia un messaggio per continuare.

agent-approval-once = { $agent } vuole eseguire quanto segue. Controlla prima di consentirlo.
agent-approval-reason-label = Motivo
agent-approval-site = { $agent } vuole usare “{ $action }” su questo sito
# Subject of the confirmations above when the agent's name is unknown.
agent-name-unknown = L’agente
agent-approval-allow-once = Consenti una volta
agent-approval-allow-site = Consenti su questo sito
agent-approval-read-in-column = Leggi nella colonna dell’agente
agent-approval-allowed-once = Consentito (solo questa volta)
agent-approval-allowed-site = Consentito (puoi revocarlo in Permessi siti)
agent-approval-deny = Non consentire
agent-approval-denied = Non consentito
agent-approval-show-tab = Mostra pannello

agent-risk-password-input = Digitazione in un campo password
agent-risk-card-input = Inserimento dei dati della carta
agent-risk-password-form = Invio di un modulo con una password
agent-risk-card-form = Invio di un modulo con i dati della carta
agent-risk-form = Invio del modulo “{ $label }” (potrebbe essere irreversibile, come un acquisto o un’eliminazione)
agent-risk-button = Pressione del pulsante “{ $label }” (potrebbe essere irreversibile, come un acquisto o un’eliminazione)
agent-risk-frame = Clic o pressione di Invio in un frame incorporato di cui non è stato possibile verificare il contenuto
agent-risk-fetch = Invio di una richiesta { $method } con i cookie ({ $url })
agent-risk-fetch-body = { $length ->
        [one] Contenuto (1 carattere):
       *[other] Contenuto ({ $length } caratteri):
    }
agent-risk-fetch-headers = { $count ->
        [one] Intestazione aggiunta dall’agente:
       *[other] Intestazioni aggiunte dall’agente ({ $count }):
    }
agent-risk-fetch-redirect = Seguire un reindirizzamento di questa richiesta, la cui destinazione non è nota in anticipo
agent-risk-upload = Passaggio di file dalla cartella di lavoro alla pagina ({ $files })
agent-risk-recipient = Destinatario: { $origin }
agent-risk-in-frame = In un frame di { $frame } incorporato in { $page }
agent-risk-devtools = Esecuzione del comando { $method } di Inspector web (può leggere e scrivere cookie e dati memorizzati, eseguire script o intercettare richieste)
agent-risk-devtools-params = { $length ->
        [one] Parametri (1 carattere):
       *[other] Parametri ({ $length } caratteri):
    }
agent-risk-script = Esecuzione di uno script che può leggere cookie e dati memorizzati, comunicare con altri siti, o premere pulsanti e inviare moduli
agent-risk-script-first = Esecuzione di uno script su { $site } (se lo consenti, questa conversazione potrà continuare a eseguire script su questo sito senza chiedere, tranne quelli sempre confermati)
agent-risk-dialog-confirm = Rispondere OK alla domanda della pagina “{ $message }”
agent-risk-dialog-prompt = Inserire “{ $text }” nella richiesta della pagina “{ $message }” e rispondere OK
agent-risk-script-code = { $length ->
        [one] Script (1 carattere):
       *[other] Script ({ $length } caratteri):
    }
agent-risk-network-mock = Modifica delle richieste o delle risposte degli URL che corrispondono a { $url } (vale per ogni sito visitato nel pannello)
agent-risk-mock-only-method = Solo richieste { $method }
agent-risk-mock-only-body = Solo richieste il cui corpo corrisponde a { $pattern }
agent-risk-mock-response-stage = Dopo la risposta del server, sostituendo la risposta reale
agent-risk-mock-fail = Farle fallire con un errore di rete ({ $error })
agent-risk-mock-status = Risposta con stato { $status }
agent-risk-mock-content-type = Tipo di contenuto: { $kind }
agent-risk-mock-response-headers = Intestazioni della risposta:
agent-risk-mock-response-body = Corpo della risposta (la pagina lo riceve come se lo inviasse il sito):
agent-risk-mock-file = Risposta con il contenuto di { $path } della cartella di lavoro, che la pagina riceve
agent-risk-mock-redirect = Invio a { $url } al loro posto
agent-risk-mock-method = Modifica del metodo in { $method }
agent-risk-mock-headers = Impostazione di queste intestazioni di richiesta:
agent-risk-mock-body = Sostituzione del corpo della richiesta con:
agent-risk-extra-headers = Aggiunta di queste intestazioni a ogni richiesta su ogni sito visitato nel pannello, finché non vengono rimosse:
agent-upload-screenshot = l’ultima istantanea, di “{ $title }” ({ $url })
agent-risk-upload-screenshot = Passaggio di { $source } alla pagina come { $name }
agent-risk-init-script = Esecuzione di questo script prima degli script della pagina su ogni pagina e ogni sito che il pannello aprirà da ora in poi, finché non viene rimosso
agent-risk-text-replace = Sostituzione del testo in questa pagina e in ogni pagina che il pannello aprirà da ora in poi, finché non viene interrotta:
agent-risk-text-replace-pair = “{ $from }” → “{ $to }”
agent-risk-file-page = Azione in un file di questo Mac ({ $url }), a cui non si applicano i permessi dei siti
agent-risk-file-read = Lettura di un file di questo Mac ({ $url }), a cui non si applicano i permessi dei siti
agent-risk-file-frames =
    { $count ->
        [one] Include anche un file mostrato in un riquadro di questa pagina:
       *[other] Include anche { $count } file mostrati in riquadri di questa pagina:
    }
agent-risk-frames-unchecked = Non è stato possibile controllare tutti i riquadri di questa pagina, quindi potrebbe mostrare anche altri file
agent-risk-unknown-page = Azione su una pagina senza sito ({ $url }), a cui non si applicano i permessi dei siti
agent-risk-cookies-read = Leggere i cookie di { $site } (inclusi quelli di accesso)
agent-risk-cookies-change = Modificare i cookie di { $site }
agent-risk-heap-snapshot = Salvare un’istantanea della memoria della pagina nella cartella di lavoro (può contenere dati della pagina)

agent-tool-list-tabs = Elenca pannelli
agent-tool-page-snapshot = Leggi la struttura della pagina
agent-tool-page-text = Leggi il testo della pagina
agent-tool-page-selection = Leggi il testo selezionato
agent-tool-page-screenshot = Acquisisci una schermata
agent-tool-search-history = Cerca nella cronologia
agent-tool-list-bookmarks = Visualizza preferiti
agent-tool-click = Fai clic
agent-tool-type = Digita
agent-tool-press-key = Premi un tasto
agent-tool-select-option = Seleziona
agent-tool-scroll = Scorri
agent-tool-wait-for = Attendi
agent-tool-navigate = Apri una pagina
agent-tool-back = Torna indietro
agent-tool-forward = Vai avanti
agent-tool-reload = Ricarica
agent-tool-open-tab = Apri un pannello
agent-tool-close-tab = Chiudi un pannello
agent-tool-fetch = Invia una richiesta al sito
agent-tool-upload-file = Passa un file
agent-tool-batch = Esegui più azioni
agent-tool-devtools-command = Comando di Inspector web
agent-tool-network-mock = Simula richieste di rete
agent-tool-har-export = Salva il traffico di rete come HAR
agent-tool-emulate = Emula un dispositivo
agent-tool-hover = Passare il puntatore
agent-tool-drag = Trascinare
agent-tool-upload-image = Passare un’immagine
agent-tool-network-response = Leggere i dettagli di rete
agent-tool-devtools-events = Leggere gli eventi di Inspector web
agent-tool-performance = Misurare le prestazioni
agent-tool-cookies = Usare i cookie
agent-tool-run = Eseguire un programma
agent-tool-flow-start = Avviare la registrazione di un flusso
agent-tool-flow-save = Salvare un flusso
agent-tool-flow-list = Vedere i flussi
agent-tool-flow-run = Eseguire un flusso
agent-tool-gif-creator = Registrare una GIF
agent-tool-browser-config = Vedere le impostazioni del browser
agent-tool-delegate = Lascia operare Haiku

agent-prompts = Prompt rapidi
agent-prompts-row-description = { $text } ({ $target }, { $delivery })
agent-prompts-add = Aggiungi prompt
agent-prompts-add-description = Scegli un nome, il prompt, i pannelli da includere e come inviarlo per aggiungere un pulsante.
agent-prompts-add-button = Aggiungi…
agent-prompts-move-up = Sposta su
agent-prompts-move-down = Sposta giù
agent-prompts-edit-button = Modifica…
agent-prompts-delete = Elimina
agent-prompts-delete-ask = Elimina…
agent-prompts-delete-title = Eliminare “{ $name }”?
agent-prompts-delete-message = Il pulsante viene rimosso dalla colonna dell’agente.
agent-prompts-add-title = Aggiungi prompt
agent-prompts-add-confirm = Aggiungi
agent-prompts-edit-title = Modifica prompt
agent-prompts-save = Salva
agent-prompts-editor-message = Facendo clic sul pulsante, il prompt viene inviato all’agente insieme ai pannelli selezionati.
agent-prompts-name-label = Nome:
agent-prompts-text-label = Prompt:
agent-prompts-target-label = Pannelli:
agent-prompts-delivery-label = Azione:
agent-prompts-name-placeholder = Confronta pannelli
agent-prompts-text-placeholder = Confronta le due pagine allegate e riassumi le differenze in una tabella.

agent-prompt-target-page = Pagina attuale
agent-prompt-target-page-and-other = Pagina attuale e un altro pannello
agent-prompt-target-space-tabs = Tutti i pannelli dello spazio
agent-prompt-target-none = Nessuno
agent-prompt-delivery-send = Invia subito
agent-prompt-delivery-insert = Inserisci nel campo messaggio

# Default quick prompts, created in the UI language. The texts ask for the answer in this language.
agent-prompt-default-summarize-name = Riassumi questa pagina
agent-prompt-default-summarize-text = Riassumi i punti chiave di questa pagina in 3-5 righe. Se la pagina non è in italiano, scrivi il riassunto in italiano.
agent-prompt-default-explain-name = Spiega in modo semplice
agent-prompt-default-explain-text = Spiega in italiano il contenuto di questa pagina in modo che lo capisca anche chi non ha conoscenze di base, chiarendo gli eventuali termini tecnici.
agent-prompt-default-compare-name = Confronta pannelli
agent-prompt-default-compare-text = Confronta le due pagine allegate e riassumi in una tabella, in italiano, cosa hanno in comune e in cosa differiscono.

agent-clients = Agenti esterni
agent-clients-allow-connections = Consenti connessioni degli agenti
agent-clients-allow-connections-description = Se disattivato, gli agenti esterni non possono connettersi: agenti nel terminale, programmi registrati qui sotto e quelli che usano impostazioni di connessione copiate. Gli agenti nella colonna agente non vengono influenzati.
agent-clients-allow-connections-note = Se disattivato, gli agenti esterni non possono connettersi. Gli agenti nella colonna agente non vengono influenzati.
agent-clients-default-space = Spazio per agenti esterni
agent-clients-default-space-description = Gli agenti esterni si collegano a questo spazio, a meno che il loro ambiente non ne indichi un altro (vedi sotto). Finché non ne scegli uno, alla prima connessione puoi sceglierlo o creare uno spazio per gli agenti. L’autorizzazione viene chiesta una volta per ogni programma e spazio.
agent-clients-connect-space = Spazio per progetto
agent-clients-connect-space-description = Per collegare un progetto a un altro spazio, indicalo nell’ambiente dell’agente.
agent-clients-create-on-connect = { $space } - Creato alla connessione
agent-clients-registered = Registrato in { $file }.
agent-clients-registered-status = Registrato
agent-clients-unregister = Annulla registrazione
agent-clients-registered-elsewhere = In { $file } è registrata un’altra copia di Noctis.
agent-clients-reregister = Registra di nuovo…
agent-clients-not-registered = Registra Noctis in { $file }.
agent-clients-register = Registra…
agent-clients-test-build = Non disponibile in una build di prova, così le impostazioni dei tuoi agenti restano invariate.
agent-clients-unknown-space = Spazio sconosciuto
agent-clients-approved = { $name } ({ $space })
agent-clients-revoke = Revoca…
agent-clients-change-failed = Impossibile modificare le impostazioni di { $client }
agent-clients-registered-title = Noctis è stato registrato in { $client }
agent-clients-registered-message = Riavvia { $client } per usarlo: le sessioni già aperte non caricano i server MCP aggiunti. Alla prima connessione ti verrà chiesto se consentirla e a quale spazio collegarlo.
agent-clients-revoke-title = Revocare il permesso di connessione di “{ $name }”?
agent-clients-revoke-message = Se è connesso, viene disconnesso. Il registro della conversazione viene mantenuto. Ti verrà chiesto di nuovo alla prossima connessione.
agent-clients-more = Altro
agent-clients-show-content = Mostra il contenuto aggiunto…
agent-clients-show-in-finder = Mostra nel Finder
agent-clients-confirm-title = Registrare Noctis in { $client }?
agent-clients-confirm-command = Noctis esegue questo comando:
agent-clients-confirm-file = Questo viene aggiunto a { $file }:
agent-clients-content-title = Aggiunto a { $client }
agent-clients-copy = Copia
agent-clients-close = Chiudi
agent-clients-manual-command = Esegui questo comando in Terminale, poi riapri { $client }.
agent-clients-manual-file = Aggiungi questo a mano in { $file } (ad esempio nell’oggetto delle impostazioni esistente), poi riapri { $client }.

agent-client-connect-title = “{ $name }” vuole connettersi a Noctis
agent-client-connect-message =
    { $path }

    Se lo consenti, potrà leggere e usare i pannelli dello spazio «{ $space }» (le conferme delle azioni appaiono comunque nella colonna dell’agente).
agent-client-connect-choose-message =
    { $path }

    Se lo consenti, potrà leggere e usare i pannelli dello spazio che scegli (le conferme delle azioni appaiono comunque nella colonna dell’agente).
agent-client-use-space = Usa «{ $space }»
agent-client-create-space = Crea uno spazio per gli agenti ({ $space })
agent-client-create-space-note = Li separa dai tuoi pannelli. Gli accessi sono condivisi con gli altri spazi dello stesso profilo.
agent-client-space-failed-title = «{ $name }» non è stato collegato
agent-client-space-failed-message = Non è stato possibile creare o salvare lo spazio della connessione. Collegati di nuovo per scegliere ancora.
agent-client-changed-message = Il programma o gli spazi sono cambiati mentre sceglievi. Collegati di nuovo per scegliere ancora.
agent-client-create-connect-message =
    { $path }

    Verrà creato uno spazio per gli agenti ({ $space }) in «{ $profile }» e collegato. Se lo consenti, potrà leggere e usare i pannelli di quello spazio (le conferme delle azioni appaiono comunque nella colonna dell’agente). Gli accessi sono condivisi con gli altri spazi di «{ $profile }».
agent-client-create-allow = Crea e consenti
agent-client-allow = Consenti
agent-client-deny = Non consentire
agent-client-bridge-missing = noctis-agent non è stato trovato
agent-client-claude-missing = Il comando claude non è stato trovato (installa Claude Code)
agent-client-home-missing = HOME non è impostata
agent-client-unreadable = Impossibile leggere { $file } (non è stato modificato)

agent-translate-no-translation = La risposta non contiene una traduzione
agent-translate-unreadable = Impossibile leggere la risposta
agent-translate-program-missing = { $program } non è stato trovato
agent-translate-launch-failed = Impossibile avviare { $program }: { $error }
agent-translate-failed = Esecuzione di { $program } non riuscita: { $error }

agent-assistant-device-not-eligible = Apple Intelligence non è disponibile su questo Mac.
agent-assistant-not-enabled = Apple Intelligence è disattivata. Attivala in Apple Intelligence e Siri in Impostazioni di Sistema.
agent-assistant-not-ready = Apple Intelligence è in preparazione. Riprova più tardi.
agent-assistant-unavailable = Apple Intelligence non è disponibile.

agent-explain-working = Spiegazione in corso…
agent-explain-continue = Continua con l’agente
agent-explain-unavailable =
    { $reason }
    Usa “Continua con l’agente” per chiedere una spiegazione all’agente a destra.
agent-explain-failed = Impossibile fornire una spiegazione. { $error }
# Replaces list markers in the explanation; include a trailing space if the language uses one.
agent-explain-bullet = •{" "}
agent-explain-chat-prompt =
    Spiega in italiano la seguente parte di questa pagina.

    { $quote }
