window-toolbar-address = Adresse
window-toolbar-navigation = Afficher ou masquer les onglets, Précédent, Suivant, Recharger
window-toggle-tabs = Afficher ou masquer les onglets
window-back = Précédent
window-forward = Suivant
window-reload = Recharger
window-stop-loading = Arrêter le chargement
window-agent = Agent
window-agent-open = Ouvrir l’agent
window-agent-close = Fermer l’agent

window-new-tab = Nouvel onglet
window-new-tab-label = Nouvel onglet
window-new-window = Nouvelle fenêtre
window-history = Historique
window-bookmarks = Signets
window-downloads = Téléchargements
window-settings = Réglages…
window-responsive-design-mode = Mode de conception adaptative
window-show-web-inspector = Afficher l’inspecteur web
window-terminal = Terminal
window-more = Plus
window-zoom = Zoom
window-zoom-out = Zoom arrière
window-zoom-in = Zoom avant
window-full-screen = Plein écran

window-address-placeholder = Rechercher ou saisir le nom d’un site web
window-address-placeholder-private = Navigation privée — Rechercher ou saisir le nom d’un site web
window-fill-password-help = Insérer un mot de passe
window-fill-password-title = Insérer le mot de passe pour { $host }
window-fill-password-message = Cliquez sur le champ du nom d’utilisateur en maintenant la touche Contrôle enfoncée, puis choisissez Remplir › Mots de passe… pour insérer un mot de passe enregistré dans l’app Mots de passe.
window-fill-password = Insérer
window-fill-password-no-field = Cette page n’a aucun champ de mot de passe à remplir.
window-reader-mode = Lecteur
window-translate = Traduire
window-ad-blocking = Blocage des publicités
window-add-bookmark = Ajouter un signet
window-secure-connection = Connexion sécurisée
window-translate-page = Traduire la page
window-translating = Traduction en cours (cliquez pour afficher l’original)
window-show-original = Afficher l’original
window-blocker-off = Aucun blocage sur { $domain } (cliquez pour bloquer)
window-blocker-on = Publicités et traqueurs bloqués sur { $domain } (cliquez pour arrêter)
window-popups-blocked = Fenêtres pop-up bloquées sur cette page
window-popups-open = Ouvrir { $url }
window-popups-always-allow = Toujours autoriser les fenêtres pop-up sur { $site }

# Inserted as { $what } into the site permission prompt, e.g. "example.com wants to use your camera".
window-permission-camera = votre caméra
window-permission-microphone = votre micro
window-permission-camera-and-microphone = votre caméra et votre micro
window-permission-location = votre position

# File name for a PDF export of a page without a title.
window-pdf-default-name = Page

window-open-link-in-new-tab = Ouvrir le lien dans un nouvel onglet
window-open-link-in-private-window = Ouvrir le lien dans une fenêtre privée
window-open-image-in-new-tab = Ouvrir l’image dans un nouvel onglet

window-find-placeholder = Rechercher dans la page
window-find-previous = Rechercher le précédent (⇧⌘G)
window-find-next = Rechercher le suivant (⌘G)
window-find-close = Fermer (Échap)

window-search = Rechercher
window-palette-placeholder = Rechercher dans les onglets, commandes, signets et l’historique
window-palette-open-hint = ↩ Nouvel onglet   ⇧↩ Cet onglet   ⌥↩ Split View   ⌘↩ Aperçu
window-palette-private = Privé
window-palette-tab = Onglet · { $space }
window-palette-search = Rechercher « { $query } » sur { $engine }
window-palette-open = Ouvrir { $url }
window-palette-ask =
    { $known ->
        [yes] Interroger { $agent } sur cette page : { $query }
       *[no] Interroger l’agent sur cette page : { $query }
    }
window-palette-terminal = Exécuter « { $command } » dans un nouveau terminal

window-new-tab-page-placeholder = Rechercher avec { $engine } ou saisir une URL
window-new-tab-page-add-shortcut = Ajouter un raccourci
window-new-tab-page-edit-shortcut = Modifier le raccourci
window-new-tab-page-edit-shortcut-menu = Modifier le raccourci…
window-new-tab-page-delete = Supprimer
window-new-tab-page-done = Terminé
window-new-tab-page-cancel = Annuler
window-new-tab-page-name = Nom

window-ai-summarize-page =
    { $known ->
        [yes] Résumer cette page avec { $agent }
       *[no] Résumer cette page avec l’agent
    }
window-ai-ask-about-page =
    { $known ->
        [yes] Interroger { $agent } sur cette page
       *[no] Interroger l’agent sur cette page
    }
window-ai-explain-selection-inline = Expliquer la sélection ici
window-ai-explain-selection =
    { $known ->
        [yes] Demander à { $agent } d’expliquer la sélection
       *[no] Demander à l’agent d’expliquer la sélection
    }
# Sent to the agent as the user's message, followed by the quoted selection.
window-ai-explain-selection-prompt = Explique en français le passage suivant de cette page.

window-peek-open-in-tab = Ouvrir dans un onglet
window-peek-close = Fermer l’aperçu
window-peek-close-tooltip = Fermer l’aperçu (Échap)
window-peek-link = Aperçu du lien

# Device name in the responsive design mode menu, e.g. "iPad Air 11-inch".
window-responsive-device-size = { $model } { $inches } pouces
window-responsive-rotate = Faire pivoter
window-responsive-scale = Échelle d’écran (devicePixelRatio)
window-responsive-iphone-user-agent = User agent iPhone
window-responsive-done = Terminé
window-responsive-custom = Personnalisé

window-theme-system = Comme le système
window-theme-light = Clair
window-theme-dark = Sombre
window-translation-engine-system = Traduction macOS (sur l’appareil)
window-translation-engine-claude = Claude Code
window-translation-engine-agy = Antigravity

window-split-divider = Largeur de Split View
window-split-view = Split View
window-split-stop = Quitter Split View
window-split-with-current = Split View avec l’onglet actuel
window-tab-reload = Recharger
window-tab-duplicate = Dupliquer l’onglet
window-tab-copy-url = Copier l’URL
window-tab-add-bookmark = Ajouter un signet
window-tab-remove-bookmark = Supprimer le signet
window-sleep-tab = Mettre l’onglet en veille
window-close-tab = Fermer l’onglet
window-agent-approval-title = Confirmation de l’agent
window-agent-approval-site = { $agent } souhaite « { $action } » sur { $site }
window-agent-approval-risk = { $agent } souhaite effectuer ceci : { $reason }
window-find-case-sensitive = Respecter la casse
window-copied-page-url = URL de la page copiée
window-copied-markdown-link = Lien Markdown copié
screenshot-select-hint = Faites glisser pour sélectionner une zone. Appuyez sur Échap pour annuler.
screenshot-saved = Capture copiée et enregistrée dans { $folder }
screenshot-copied = Capture copiée
screenshot-failed = Impossible de prendre la capture
# File name of a screenshot; date and time come as 2026-12-19 and 16.40.12.
screenshot-file-name = Capture d’écran { $date } à { $time }
