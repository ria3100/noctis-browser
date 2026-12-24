terminal-close = Fermer le terminal
terminal-cancel = Annuler

terminal-strip-add = Nouveau terminal

terminal-paste-title = Coller ce texte ?
terminal-paste-warning = Il pourrait être exécuté comme une commande.
terminal-paste = Coller
terminal-paste-more =
    { $lines ->
        [0] … et { $chars } caractères de plus. Le texte se termine par :
        [one] … et { $chars } caractères de plus sur 1 ligne de plus. Le texte se termine par :
       *[other] … et { $chars } caractères de plus sur { $lines } lignes de plus. Le texte se termine par :
    }
terminal-clipboard-read-title = Autoriser un programme du terminal à lire le presse-papiers ?
terminal-clipboard-read-warning = Un programme du terminal tente de lire le presse-papiers. Ce qu’il lit peut être envoyé ailleurs, par exemple à un autre ordinateur via SSH. Le presse-papiers contient :
terminal-clipboard-read-allow = Autoriser
terminal-clipboard-read-deny = Ne pas autoriser

terminal-command-failed = Échec de la commande (code de sortie { $code })
terminal-command-finished = Commande terminée
# Notification body: where the command ran, and how long it took.
terminal-notification-body = { $place } · { $elapsed }
terminal-of-space = Terminal de l’espace « { $name } »
terminal-elapsed-seconds = { $seconds } s
terminal-elapsed-minutes = { $minutes } min { $seconds } s
terminal-elapsed-hours = { $hours } h { $minutes } min
terminal-close-window = Fermer la fenêtre
terminal-quit = Quitter
terminal-turn-off = Désactiver
terminal-close-running-title-terminal = Fermer ce terminal ?
terminal-close-running-title-window = Fermer cette fenêtre ?
terminal-close-running-title-quit = Quitter Noctis ?
terminal-turn-off-running-title = Désactiver le terminal ?
terminal-close-running-message =
    { $count ->
        [one] Un programme est encore en cours d’exécution dans un terminal. La fermeture l’arrêtera.
       *[other] Des programmes sont encore en cours d’exécution dans { $count } terminaux. La fermeture les arrêtera.
    }
