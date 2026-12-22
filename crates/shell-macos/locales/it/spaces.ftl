spaces-personal = Personale
spaces-main = Principale

spaces-new-tab = Nuovo pannello
spaces-new-space = Nuovo spazio…
spaces-new-tab-in-space = Apri un nuovo pannello in questo spazio
spaces-new-tab-in-named-space = Apri un nuovo pannello in “{ $name }”
# VoiceOver label of a space heading; pressing it makes the space current.
spaces-header-accessibility = { $name }, spazio
spaces-collapse = Comprimi “{ $name }”
spaces-expand = Espandi “{ $name }”
spaces-strip = Spazi
spaces-strip-item =
    { $mark ->
        [busy] { $name }, in corso
        [attention] { $name }, richiede attenzione
        [unread] { $name }, notifiche non lette
       *[none] { $name }
    }
spaces-edit-menu = Modifica spazio…
spaces-delete-menu = Elimina spazio…
spaces-run-recipe = Esegui ricetta

spaces-new-title = Nuovo spazio
spaces-create = Crea
spaces-edit-title = Modifica spazio
spaces-save = Salva
spaces-cancel = Annulla
spaces-editor-description = Gli spazi dello stesso profilo condividono accessi (cookie), cronologia e preferiti.
spaces-editor-name = Nome:
spaces-editor-name-placeholder = Lavoro
spaces-editor-key = Chiave:
spaces-editor-key-note =
    Lettere minuscole, numeri, - e _.
    Usata per la cartella di lavoro (~/.noctis/…) e, con la chiave del profilo, per NOCTIS_CONNECT_SPACE (profilo/spazio) degli agenti esterni.
spaces-editor-key-taken = Un altro spazio usa già questa chiave.
spaces-editor-key-folder-exists = Esiste già una cartella di lavoro con questa chiave.
spaces-editor-icon = Icona:
spaces-editor-color = Colore:

spaces-delete-last = L’ultimo spazio non può essere eliminato
spaces-delete-title = Eliminare “{ $name }”?
spaces-delete-description = I pannelli di questo spazio vengono chiusi, i suoi terminali in esecuzione terminati e le sue conversazioni e ricette eliminate. Viene eliminato anche il profilo “{ $profile }”, con cookie, dati dei siti, cronologia e preferiti. La cartella di lavoro viene mantenuta. Questa azione non può essere annullata.
spaces-delete-description-keep-data = I pannelli di questo spazio vengono chiusi, i suoi terminali in esecuzione terminati e le sue conversazioni e ricette eliminate. Cookie, dati dei siti, cronologia e preferiti vengono mantenuti, perché altri spazi li condividono. La cartella di lavoro viene mantenuta. Questa azione non può essere annullata.
spaces-delete = Elimina

spaces-icon-person = Persona
spaces-icon-briefcase = Valigetta
spaces-icon-house = Casa
spaces-icon-book = Libro
spaces-icon-graduationcap = Scuola
spaces-icon-hammer = Martello
spaces-icon-paintbrush = Pennello
spaces-icon-flask = Provetta
spaces-icon-cart = Carrello
spaces-icon-airplane = Aereo
spaces-icon-gamecontroller = Giochi
spaces-icon-music-note = Musica
spaces-icon-heart = Cuore
spaces-icon-star = Stella

spaces-color-blue = Blu
spaces-color-purple = Viola
spaces-color-pink = Rosa
spaces-color-red = Rosso
spaces-color-orange = Arancione
spaces-color-yellow = Giallo
spaces-color-green = Verde
spaces-color-teal = Verde acqua
spaces-color-gray = Grigio
spaces-show-working-folder = Mostra cartella di lavoro nel Finder
spaces-working-folder-failed = Impossibile creare la cartella di lavoro
spaces-key-change-failed = Impossibile modificare la chiave
spaces-key-change-folder-exists = Esiste già un elemento in { $path }, quindi la cartella di lavoro non è stata rinominata. La chiave non è stata modificata.
spaces-key-change-move-failed = Impossibile rinominare la cartella di lavoro, quindi la chiave non è stata modificata: { $error }
spaces-key-change-save-failed = Impossibile salvare la modifica: la cartella di lavoro è stata ripristinata e la chiave non è stata modificata: { $error }
spaces-key-change-restore-failed = Impossibile salvare la modifica e ripristinare la cartella di lavoro. Ora si trova in { $path }. ({ $error })
spaces-space-in-profile = { $space } ({ $profile })
spaces-profile-label = Profilo:
spaces-new-profile = Nuovo profilo
spaces-profile-name-label = Nome profilo:
spaces-profile-key-label = Chiave profilo:
spaces-profile-name-placeholder = Lavoro
spaces-profile-key-note =
    Lettere minuscole, numeri, - e _.
    Dà il nome alla cartella che raccoglie le cartelle di lavoro dei suoi spazi (~/.noctis/…) ed è la prima parte di NOCTIS_CONNECT_SPACE.
spaces-profile-key-taken = Un altro profilo usa già questa chiave.
spaces-profile-key-folder-exists = In ~/.noctis esiste già una cartella con questa chiave.
spaces-profile-edit-title = Modifica profilo
spaces-profile-editor-description = Spazi di questo profilo: { $spaces }. Condividono accessi (cookie), cronologia e preferiti.
spaces-edit-profile-menu = Modifica profilo…
spaces-delete-profile-menu = Elimina profilo…
spaces-profile-delete-last = L’ultimo profilo non può essere eliminato
spaces-profile-delete-title = Eliminare il profilo “{ $name }”?
spaces-profile-delete-description =
    { $count ->
        [one] Lo spazio { $spaces } viene eliminato con pannelli, conversazioni e ricette, e i suoi terminali in esecuzione vengono terminati.
       *[other] Gli spazi { $spaces } vengono eliminati con pannelli, conversazioni e ricette, e i loro terminali in esecuzione vengono terminati.
    } Vengono eliminati anche cookie, dati dei siti, cronologia e preferiti del profilo. Le cartelle di lavoro vengono mantenute. Questa azione non può essere annullata.
