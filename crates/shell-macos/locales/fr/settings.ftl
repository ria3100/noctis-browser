settings-title = Réglages
settings-window-title = Réglages - { $pane }
settings-close = Fermer les réglages
settings-close-tooltip = Fermer les réglages (Échap)

settings-pane-general = Général
settings-pane-appearance = Apparence
settings-pane-tabs = Onglets
settings-pane-agent = Agent
settings-pane-privacy = Confidentialité
settings-pane-extensions = Extensions
settings-pane-site-permissions = Autorisations des sites

settings-language = Langue
settings-language-description = Prend effet après le redémarrage de noctis. Même réglage que Langue et région dans Réglages Système.
settings-language-system = Comme le système
settings-language-restart-title = Redémarrez pour appliquer la nouvelle langue
settings-language-restart = Redémarrer

settings-search = Recherche
settings-search-engine = Moteur de recherche
settings-search-engine-description = Utilisé lorsque vous saisissez autre chose qu’une URL dans la barre d’adresse
settings-translation = Traduction
settings-page-translation = Traduction des pages
settings-page-translation-description = Si vous choisissez un agent, la traduction est confiée à son modèle léger (les fenêtres privées utilisent la traduction de macOS)

settings-theme = Thème
settings-theme-description = Les fenêtres privées sont toujours sombres
settings-sidebar-widgets = Widgets de la barre latérale
settings-clock = Horloge

settings-tab-sleep = Mettre en veille les onglets inutilisés
settings-tab-sleep-description = Ferme les pages des onglets non affichés pendant cette durée pour libérer de la mémoire (elles se rechargent à l’affichage). Les onglets qui lisent du son, utilisent la caméra, le micro ou le partage d’écran, ou sont en image dans l’image ne sont pas mis en veille
settings-tab-sleep-never = Jamais
settings-tab-sleep-minutes = { $minutes } minutes
settings-tab-sleep-hours = { $hours ->
    [one] 1 heure
   *[other] { $hours } heures
}
settings-new-tab = Nouvel onglet
settings-new-tab-terminal = Ouvrir le terminal
settings-new-tab-terminal-description = L’ouverture d’un nouvel onglet ouvre aussi le terminal du bas dans cet onglet
settings-new-tab-agent = Ouvrir l’agent
settings-new-tab-agent-description = L’ouverture d’un nouvel onglet ouvre aussi la colonne de l’agent dans cet onglet (sauf dans les fenêtres privées)

settings-content-blocking = Bloquer les publicités et les traqueurs
settings-content-blocking-description = Bloque les publicités et les traqueurs et masque les bannières de consentement aux cookies (listes EasyList, EasyPrivacy, EasyList Cookie et AdGuard Japanese, mises à jour tous les 4 jours). Désactivez le blocage pour un site avec le bouton en forme de bouclier dans la barre d’adresse.
settings-browsing-data = Données de navigation
settings-cache = Cache
settings-site-data = Cookies et données de sites
settings-site-data-description = Vous déconnecte des sites
settings-clear = Effacer…
settings-development = Développement
settings-use-terminal = Utiliser le terminal
settings-use-terminal-description = Permet d’ouvrir un terminal en bas de la fenêtre
settings-use-terminal-description-closing = Permet d’ouvrir un terminal en bas de la fenêtre. Les terminaux ouverts se fermeront à la fermeture des Réglages
settings-close-window-shortcut = Fermer les fenêtres avec ⇧⌘W
settings-close-window-shortcut-description = Si cette option est désactivée, ⇧⌘W ne fait rien, pour ne pas fermer une fenêtre par erreur. Fichier > Fermer la fenêtre reste disponible.
settings-tour = Présentation
settings-tour-description = L’introduction affichée au premier lancement
settings-tour-show = Afficher la présentation…
settings-default-browser = Navigateur par défaut
settings-default-browser-description = Ouvre dans noctis les liens des autres apps
settings-default-browser-is-default = noctis est votre navigateur par défaut
settings-default-browser-make = Définir par défaut…
settings-page-zoom = Zoom de la page
settings-default-zoom = Zoom par défaut
settings-default-zoom-description = Zoom des pages sans zoom propre. Zoomer sur une page le mémorise pour ce site (sauf dans les fenêtres privées)
settings-site-zoom-reset = Réinitialiser
settings-terminal = Terminal
settings-terminal-theme = Thème
settings-terminal-theme-description = Couleurs et fond du terminal. Ces réglages priment sur votre configuration Ghostty (~/.config/ghostty/config)
settings-terminal-theme-dark = Sombre
settings-terminal-theme-light = Clair
settings-terminal-theme-system = Comme le système
settings-terminal-theme-name = Thème Ghostty
settings-terminal-theme-name-description = Un nom de thème comme « Nord », ou « light:A,dark:B » pour les deux
settings-terminal-font = Police
settings-terminal-font-size = Taille de police
settings-terminal-scrollback = Historique de défilement
settings-terminal-scrollback-description = Mémoire conservée pour les lignes sorties de la vue
settings-terminal-option-as-meta = Utiliser Option comme Méta
settings-terminal-option-as-meta-description = Les combinaisons avec Option envoient Méta (Échap) au lieu de saisir des caractères spéciaux
settings-terminal-notify = Notifier à la fin des commandes longues
settings-terminal-notify-description = Affiche une notification lorsqu’une commande longue se termine pendant que vous ne regardez pas
settings-terminal-from-ghostty = Configuration Ghostty
settings-terminal-points = { $size } pt
settings-terminal-megabytes = { $size } Mo
settings-agent-confirm = Actions à confirmer
settings-agent-confirm-description = Les actions difficiles à annuler (boutons comme Acheter ou Supprimer, envoi de formulaires, requêtes avec cookies, scripts lisant les cookies ou le stockage) sont toujours confirmées
settings-agent-confirm-site = La première fois sur chaque site
settings-agent-confirm-risky = Seulement les actions difficiles à annuler
settings-search-suggestions = Suggestions du moteur de recherche
settings-search-suggestions-description = Envoie ce que vous tapez dans la barre d’adresse au moteur de recherche pour afficher ses suggestions (Google, DuckDuckGo et Brave Search). Jamais dans les fenêtres privées
settings-terminal-prevent-sleep = Empêcher la suspension pendant l’exécution
settings-terminal-prevent-sleep-description = Garde le Mac éveillé pendant qu’un terminal exécute une commande ou qu’un agent travaille. L’écran peut tout de même s’éteindre.
