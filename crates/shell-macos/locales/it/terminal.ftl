terminal-close = Chiudi terminale
terminal-cancel = Annulla

terminal-strip-add = Nuovo terminale

terminal-paste-title = Incollare questo testo?
terminal-paste-warning = Potrebbe essere eseguito come comando.
terminal-paste = Incolla
terminal-paste-more =
    { $lines ->
        [0] …e altri { $chars } caratteri. Termina con:
        [one] …e altri { $chars } caratteri su 1 altra riga. Termina con:
       *[other] …e altri { $chars } caratteri su altre { $lines } righe. Termina con:
    }
terminal-clipboard-read-title = Consentire a un programma del terminale di leggere gli appunti?
terminal-clipboard-read-warning = Un programma del terminale sta cercando di leggere gli appunti. Ciò che legge può essere inviato altrove, ad esempio a un altro computer tramite SSH. Gli appunti contengono:
terminal-clipboard-read-allow = Consenti
terminal-clipboard-read-deny = Non consentire

terminal-command-failed = Comando non riuscito (codice di uscita { $code })
terminal-command-finished = Comando completato
# Notification body: where the command ran, and how long it took.
terminal-notification-body = { $place } · { $elapsed }
terminal-of-space = Terminale dello spazio “{ $name }”
terminal-elapsed-seconds = { $seconds } s
terminal-elapsed-minutes = { $minutes } min { $seconds } s
terminal-elapsed-hours = { $hours } h { $minutes } min
terminal-close-window = Chiudi finestra
terminal-quit = Esci
terminal-turn-off = Disattiva
terminal-close-running-title-terminal = Chiudere questo terminale?
terminal-close-running-title-window = Chiudere questa finestra?
terminal-close-running-title-quit = Uscire da Noctis?
terminal-turn-off-running-title = Disattivare il terminale?
terminal-close-running-message =
    { $count ->
        [one] Un programma è ancora in esecuzione in un terminale. Chiudendo verrà terminato.
       *[other] Ci sono programmi ancora in esecuzione in { $count } terminali. Chiudendo verranno terminati.
    }
