terminal-close = Fermer le terminal
terminal-cancel = Annuler

terminal-strip-page = Page
terminal-strip-current-tab = Terminal de l’onglet actuel
terminal-strip-current-tab-named = Terminal de l’onglet actuel ({ $title })
terminal-strip-add = Ajouter un terminal d’espace

terminal-paste-title = Coller ce texte ?
terminal-paste-warning = Il pourrait être exécuté comme une commande.
terminal-paste = Coller

terminal-command-failed = Échec de la commande (code de sortie { $code })
terminal-command-finished = Commande terminée
# Notification body: where the command ran, and how long it took.
terminal-notification-body = { $place } · { $elapsed }
terminal-of-tab = Terminal de l’onglet « { $title } »
terminal-of-space = Terminal de l’espace « { $name } »
terminal-elapsed-seconds = { $seconds } s
terminal-elapsed-minutes = { $minutes } min { $seconds } s
terminal-elapsed-hours = { $hours } h { $minutes } min
terminal-close-tab = Fermer l’onglet
terminal-close-tabs = Fermer les onglets
terminal-close-window = Fermer la fenêtre
terminal-quit = Quitter
terminal-close-running-title-terminal = Fermer ce terminal ?
terminal-close-running-title-tab = Fermer cet onglet ?
terminal-close-running-title-tabs = Fermer ces onglets ?
terminal-close-running-title-window = Fermer cette fenêtre ?
terminal-close-running-title-quit = Quitter Noctis ?
terminal-close-running-message =
    { $count ->
        [one] Un programme est encore en cours d’exécution dans un terminal. La fermeture l’arrêtera.
       *[other] Des programmes sont encore en cours d’exécution dans { $count } terminaux. La fermeture les arrêtera.
    }
