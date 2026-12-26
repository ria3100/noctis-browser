agent-external = Agent externe
agent-cancel = Annuler
agent-list-separator = {", "}
agent-not-found = { $agent } ({ $program }) est introuvable. Installez-le et connectez-vous, puis renvoyez le message.
agent-summarize-prompt = Résume cette page en français.

agent-chat-picker = Agent
agent-chat-new = Nouvel agent
agent-chat-more = Plus
agent-chat-hidden-tabs = Onglets masqués
agent-chat-hidden-tabs-header = { $count ->
        [one] 1 onglet masqué
       *[other] { $count } onglets masqués
    }
agent-chat-show-hidden-tab = Afficher dans la barre latérale
agent-chat-width = Largeur de l’agent
agent-chat-message = Message
agent-chat-message-placeholder = Message
agent-chat-external-placeholder = Donnez vos instructions depuis l’agent externe
agent-chat-send = Envoyer
agent-chat-send-tooltip = Envoyer (Entrée)
agent-chat-stop = Arrêter
agent-chat-attach = Joindre un onglet
agent-chat-attach-none = Aucun onglet à joindre
agent-chat-detach = Retirer la pièce jointe
agent-chat-detach-tooltip = { $title } (cliquez pour retirer)
agent-chat-compare-header = Onglet à comparer avec l’onglet actuel
agent-chat-compare-none = Aucun onglet à comparer
agent-chat-external-session = Connexion d’un agent externe
agent-chat-connect-external = Connecter depuis un agent externe…
agent-chat-subtitle-model = { $agent } · { $model }
agent-chat-copy-command = Copier la commande de connexion (Claude Code)
agent-chat-copy-config = Copier les réglages de connexion (JSON MCP)
agent-chat-model = Modèle
agent-chat-effort = Effort de réflexion
agent-chat-effort-low = Faible
agent-chat-effort-medium = Moyen
agent-chat-effort-high = Élevé
agent-chat-default-choice = Par défaut
agent-chat-delegate = Laisser Haiku piloter le navigateur
agent-chat-delegate-tooltip = La conversation reste sur le modèle choisi ; les actions sur la page sont confiées à un sous-agent Haiku
agent-chat-save-recipe = Créer une recette à partir de la conversation…
agent-chat-auto-approve = Ne pas confirmer les actions sur la page
agent-chat-clear = Effacer la conversation (/clear)
agent-chat-delete = Supprimer l’agent
agent-chat-external-intro =
    Permet à un agent exécuté en dehors de Noctis (comme la CLI Claude Code) de lire et de piloter les onglets de « { $space } ». Les autres espaces ne sont pas concernés.

    Copiez la commande ou les réglages de connexion depuis « … » en haut à droite, puis exécutez-la dans Terminal ou collez-les dans les réglages de votre client MCP. L’agent ne peut se connecter que lorsque Noctis est ouvert. Les confirmations et l’historique des actions s’affichent dans cet agent. Pour mettre fin à la connexion, supprimez cet agent.
agent-chat-intro = { $agent } peut lire et piloter les onglets de « { $space } ». Les autres espaces ne sont pas concernés.
agent-chat-start = Envoyez un message pour lancer un agent Claude Code dans cet espace. Vous pouvez aussi choisir un agent avec le bouton en haut à droite.
agent-chat-typing = En attente de réponse
agent-chat-prompt-settings = Modifier les requêtes rapides

agent-notice-denied = Noctis a refusé { $tool } (les actions en dehors du navigateur ne sont pas autorisées)
agent-notice-interrupted = L’agent a été arrêté, car vous avez utilisé un onglet qu’il pilotait. Envoyez un message pour continuer.

agent-approval-once = { $agent } souhaite effectuer l’action suivante. Vérifiez-la avant de l’autoriser.
agent-approval-reason-label = Motif
agent-approval-site = { $agent } souhaite utiliser « { $action } » sur ce site
# Subject of the confirmations above when the agent's name is unknown.
agent-name-unknown = L’agent
agent-approval-allow-once = Autoriser une fois
agent-approval-allow-site = Autoriser sur ce site
agent-approval-read-in-column = Lire dans la colonne de l’agent
agent-approval-allowed-once = Autorisé (cette fois uniquement)
agent-approval-allowed-site = Autorisé (révocable dans Autorisations des sites)
agent-approval-deny = Ne pas autoriser
agent-approval-denied = Non autorisé
agent-approval-show-tab = Afficher l’onglet

agent-risk-password-input = Saisie dans un champ de mot de passe
agent-risk-card-input = Saisie de coordonnées bancaires
agent-risk-password-form = Envoi d’un formulaire contenant un mot de passe
agent-risk-card-form = Envoi d’un formulaire contenant des coordonnées bancaires
agent-risk-form = Envoi du formulaire « { $label } » (peut être irréversible, comme un achat ou une suppression)
agent-risk-button = Clic sur « { $label } » (peut être irréversible, comme un achat ou une suppression)
agent-risk-frame = Clic ou appui sur Entrée dans un cadre intégré dont le contenu n’a pas pu être vérifié
agent-risk-fetch = Envoi d’une requête { $method } avec les cookies ({ $url })
agent-risk-fetch-body = { $length ->
        [one] Contenu (1 caractère) :
       *[other] Contenu ({ $length } caractères) :
    }
agent-risk-fetch-headers = { $count ->
        [one] En-tête ajouté par l’agent :
       *[other] En-têtes ajoutés par l’agent ({ $count }) :
    }
agent-risk-fetch-redirect = Suivi d’une redirection de cette requête, dont la destination n’est pas connue à l’avance
agent-risk-upload = Transmission de fichiers du dossier de travail à la page ({ $files })
agent-risk-recipient = Destinataire : { $origin }
agent-risk-in-frame = Dans un cadre de { $frame } intégré à { $page }
agent-risk-devtools = Exécution de la commande { $method } de l’inspecteur web (peut lire et modifier les cookies et les données stockées, exécuter des scripts ou intercepter des requêtes)
agent-risk-devtools-params = { $length ->
        [one] Paramètres (1 caractère) :
       *[other] Paramètres ({ $length } caractères) :
    }
agent-risk-script = Exécution d’un script pouvant lire les cookies et les données stockées, communiquer avec d’autres sites, ou cliquer sur des boutons et envoyer des formulaires
agent-risk-script-first = Exécution d’un script sur { $site } (si vous l’autorisez, cette conversation pourra continuer à exécuter des scripts sur ce site sans demander, sauf ceux toujours confirmés)
agent-risk-dialog-confirm = Répondre OK à la question de la page « { $message } »
agent-risk-dialog-prompt = Saisir « { $text } » dans l’invite de la page « { $message } » et répondre OK
agent-risk-script-code = { $length ->
        [one] Script (1 caractère) :
       *[other] Script ({ $length } caractères) :
    }
agent-risk-network-mock = Modification des requêtes ou des réponses des URL correspondant à { $url } (s’applique à tous les sites visités dans l’onglet)
agent-risk-mock-only-method = Seulement les requêtes { $method }
agent-risk-mock-only-body = Seulement les requêtes dont le corps correspond à { $pattern }
agent-risk-mock-response-stage = Après la réponse du serveur, en remplaçant la vraie réponse
agent-risk-mock-fail = Échec avec une erreur réseau ({ $error })
agent-risk-mock-status = Réponse avec le statut { $status }
agent-risk-mock-content-type = Type de contenu : { $kind }
agent-risk-mock-response-headers = En-têtes de réponse :
agent-risk-mock-response-body = Corps de la réponse (la page le reçoit comme s’il venait du site) :
agent-risk-mock-file = Réponse avec le contenu de { $path } du dossier de travail, que la page reçoit
agent-risk-mock-redirect = Envoi à { $url } à la place
agent-risk-mock-method = Changement de leur méthode en { $method }
agent-risk-mock-headers = Définition de ces en-têtes de requête :
agent-risk-mock-body = Remplacement du corps de la requête par :
agent-risk-extra-headers = Ajout de ces en-têtes à chaque requête sur tous les sites visités dans l’onglet, jusqu’à leur suppression :
agent-upload-screenshot = la dernière capture d’écran, de « { $title } » ({ $url })
agent-risk-upload-screenshot = Transmission de { $source } à la page sous le nom { $name }
agent-risk-init-script = Exécution de ce script avant les scripts de la page sur chaque page et chaque site que l’onglet ouvrira désormais, jusqu’à sa suppression
agent-risk-text-replace = Remplacement de texte sur cette page et sur chaque page que l’onglet ouvrira désormais, jusqu’à son arrêt :
agent-risk-text-replace-pair = « { $from } » → « { $to } »
agent-risk-file-page = Action dans un fichier de ce Mac ({ $url }), auquel les autorisations des sites ne s’appliquent pas
agent-risk-file-read = Lecture d’un fichier de ce Mac ({ $url }), auquel les autorisations des sites ne s’appliquent pas
agent-risk-file-frames =
    { $count ->
        [one] Inclut aussi un fichier affiché dans un cadre de cette page :
       *[other] Inclut aussi { $count } fichiers affichés dans des cadres de cette page :
    }
agent-risk-frames-unchecked = Tous les cadres de cette page n’ont pas pu être vérifiés ; elle peut donc aussi afficher d’autres fichiers
agent-risk-unknown-page = Action sur une page sans site ({ $url }), à laquelle les autorisations des sites ne s’appliquent pas
agent-risk-cookies-read = Lire les cookies de { $site } (y compris les cookies de connexion)
agent-risk-cookies-change = Modifier les cookies de { $site }
agent-risk-heap-snapshot = Enregistrer un instantané de la mémoire de la page dans le dossier de travail (il peut contenir des données de la page)

agent-tool-list-tabs = Lister les onglets
agent-tool-page-snapshot = Lire la structure de la page
agent-tool-page-text = Lire le texte de la page
agent-tool-page-selection = Lire le texte sélectionné
agent-tool-page-screenshot = Faire une capture d’écran
agent-tool-search-history = Rechercher dans l’historique
agent-tool-list-bookmarks = Consulter les signets
agent-tool-click = Cliquer
agent-tool-type = Saisir
agent-tool-press-key = Appuyer sur une touche
agent-tool-select-option = Sélectionner
agent-tool-scroll = Faire défiler
agent-tool-wait-for = Attendre
agent-tool-navigate = Ouvrir une page
agent-tool-back = Revenir en arrière
agent-tool-forward = Avancer
agent-tool-reload = Recharger
agent-tool-open-tab = Ouvrir un onglet
agent-tool-close-tab = Fermer un onglet
agent-tool-fetch = Envoyer une requête au site
agent-tool-upload-file = Transmettre un fichier
agent-tool-batch = Exécuter plusieurs actions
agent-tool-devtools-command = Commande de l’inspecteur web
agent-tool-network-mock = Simuler des requêtes réseau
agent-tool-har-export = Enregistrer le trafic réseau en HAR
agent-tool-emulate = Émuler un appareil
agent-tool-hover = Survoler
agent-tool-drag = Glisser
agent-tool-upload-image = Transmettre une image
agent-tool-network-response = Lire les détails réseau
agent-tool-devtools-events = Lire les événements de l’inspecteur web
agent-tool-performance = Mesurer les performances
agent-tool-cookies = Utiliser les cookies
agent-tool-run = Exécuter un programme
agent-tool-flow-start = Démarrer l’enregistrement d’un parcours
agent-tool-flow-save = Enregistrer un parcours
agent-tool-flow-list = Voir les parcours
agent-tool-flow-run = Exécuter un parcours
agent-tool-gif-creator = Enregistrer un GIF
agent-tool-browser-config = Voir les réglages du navigateur
agent-tool-delegate = Laisser Haiku piloter

agent-prompts = Requêtes rapides
agent-prompts-row-description = { $text } ({ $target }, { $delivery })
agent-prompts-add = Ajouter une requête
agent-prompts-add-description = Choisissez un nom, la requête, les onglets à transmettre et le mode d’envoi : un bouton est ajouté.
agent-prompts-add-button = Ajouter…
agent-prompts-move-up = Monter
agent-prompts-move-down = Descendre
agent-prompts-edit-button = Modifier…
agent-prompts-delete = Supprimer
agent-prompts-delete-ask = Supprimer…
agent-prompts-delete-title = Supprimer « { $name } » ?
agent-prompts-delete-message = Son bouton est retiré de la colonne de l’agent.
agent-prompts-add-title = Ajouter une requête
agent-prompts-add-confirm = Ajouter
agent-prompts-edit-title = Modifier la requête
agent-prompts-save = Enregistrer
agent-prompts-editor-message = Un clic sur le bouton transmet la requête à l’agent avec les onglets ciblés.
agent-prompts-name-label = Nom :
agent-prompts-text-label = Requête :
agent-prompts-target-label = Onglets :
agent-prompts-delivery-label = Action :
agent-prompts-name-placeholder = Comparer les onglets
agent-prompts-text-placeholder = Compare les deux pages jointes et résume les différences dans un tableau.

agent-prompt-target-page = Page actuelle
agent-prompt-target-page-and-other = Page actuelle et un autre onglet
agent-prompt-target-space-tabs = Tous les onglets de l’espace
agent-prompt-target-none = Aucun
agent-prompt-delivery-send = Envoyer immédiatement
agent-prompt-delivery-insert = Placer dans le champ de message

# Default quick prompts, created in the UI language. The texts ask for the answer in this language.
agent-prompt-default-summarize-name = Résumer cette page
agent-prompt-default-summarize-text = Résume les points clés de cette page en 3 à 5 lignes. Si la page n’est pas en français, rédige le résumé en français.
agent-prompt-default-explain-name = Expliquer simplement
agent-prompt-default-explain-text = Explique le contenu de cette page en français de façon compréhensible sans connaissances préalables, en vulgarisant les termes techniques.
agent-prompt-default-compare-name = Comparer les onglets
agent-prompt-default-compare-text = Compare les deux pages jointes et résume en français, dans un tableau, leurs points communs et leurs différences.

agent-clients = Agents externes
agent-clients-allow-connections = Autoriser les connexions d’agents
agent-clients-allow-connections-description = Si cette option est désactivée, les agents externes ne peuvent pas se connecter : agents du terminal, programmes enregistrés ci-dessous et ceux qui utilisent des réglages de connexion copiés. Les agents de la colonne d’agent ne sont pas concernés.
agent-clients-allow-connections-note = Si cette option est désactivée, les agents externes ne peuvent pas se connecter. Les agents de la colonne d’agent ne sont pas concernés.
agent-clients-default-space = Espace des agents externes
agent-clients-default-space-description = Les agents externes se connectent à cet espace, sauf si leur environnement en indique un autre (voir ci-dessous). Tant qu’aucun n’est choisi, la première connexion permet de le choisir ou de créer un espace pour les agents. Votre autorisation est demandée une fois par programme et par espace.
agent-clients-connect-space = Espace par projet
agent-clients-connect-space-description = Pour connecter un projet à un autre espace, indiquez-le dans l’environnement de l’agent.
agent-clients-create-on-connect = { $space } - Créé à la connexion
agent-clients-registered = Enregistré dans { $file }.
agent-clients-registered-status = Enregistré
agent-clients-unregister = Désenregistrer
agent-clients-registered-elsewhere = Un Noctis situé à un autre emplacement est enregistré dans { $file }.
agent-clients-reregister = Réenregistrer…
agent-clients-not-registered = Enregistre Noctis dans { $file }.
agent-clients-register = Enregistrer…
agent-clients-test-build = Non disponible dans une version de test, afin que les réglages de vos agents restent inchangés.
agent-clients-unknown-space = Espace inconnu
agent-clients-approved = { $name } ({ $space })
agent-clients-revoke = Révoquer…
agent-clients-change-failed = Impossible de modifier les réglages pour { $client }
agent-clients-registered-title = Noctis a été enregistré dans { $client }
agent-clients-registered-message = Relancez { $client } pour l’utiliser : les sessions déjà ouvertes ne chargent pas les serveurs MCP ajoutés. Lors de la première connexion, il vous sera demandé d’autoriser la connexion et de choisir l’espace auquel se connecter.
agent-clients-revoke-title = Révoquer l’autorisation de connexion de « { $name } » ?
agent-clients-revoke-message = La connexion en cours est interrompue. L’historique de la conversation est conservé. L’autorisation vous sera redemandée lors de la prochaine connexion.
agent-clients-more = Plus
agent-clients-show-content = Afficher le contenu ajouté…
agent-clients-show-in-finder = Afficher dans le Finder
agent-clients-confirm-title = Enregistrer Noctis dans { $client } ?
agent-clients-confirm-command = Noctis exécute cette commande :
agent-clients-confirm-file = Ceci est ajouté à { $file } :
agent-clients-content-title = Ajouté à { $client }
agent-clients-copy = Copier
agent-clients-close = Fermer
agent-clients-manual-command = Exécutez cette commande dans Terminal, puis relancez { $client }.
agent-clients-manual-file = Ajoutez ceci à la main dans { $file } (par exemple dans l’objet de réglages existant), puis relancez { $client }.

agent-client-connect-title = « { $name } » souhaite se connecter à Noctis
agent-client-connect-message =
    { $path }

    Si vous l’autorisez, il pourra lire et piloter les onglets de l’espace « { $space } » (les demandes de confirmation des actions s’affichent toujours dans la colonne de l’agent).
agent-client-connect-choose-message =
    { $path }

    Si vous l’autorisez, il pourra lire et piloter les onglets de l’espace choisi (les demandes de confirmation des actions s’affichent toujours dans la colonne de l’agent).
agent-client-use-space = Utiliser « { $space } »
agent-client-create-space = Créer un espace pour les agents ({ $space })
agent-client-create-space-note = Les sépare de vos propres onglets. Les connexions sont partagées avec les autres espaces du même profil.
agent-client-space-failed-title = « { $name } » n’a pas été connecté
agent-client-space-failed-message = L’espace de la connexion n’a pas pu être créé ou enregistré. Connectez-vous de nouveau pour choisir encore.
agent-client-changed-message = Le programme ou les espaces ont changé pendant votre choix. Connectez-vous de nouveau pour choisir encore.
agent-client-create-connect-message =
    { $path }

    Un espace pour les agents ({ $space }) sera créé dans « { $profile } » et connecté. Si vous l’autorisez, il pourra lire et piloter les onglets de cet espace (les demandes de confirmation des actions s’affichent toujours dans la colonne de l’agent). Les connexions sont partagées avec les autres espaces de « { $profile } ».
agent-client-create-allow = Créer et autoriser
agent-client-allow = Autoriser
agent-client-deny = Ne pas autoriser
agent-client-bridge-missing = noctis-agent est introuvable
agent-client-claude-missing = La commande claude est introuvable (installez Claude Code)
agent-client-home-missing = HOME n’est pas défini
agent-client-unreadable = Impossible de lire { $file } (aucune modification effectuée)

agent-translate-no-translation = La réponse ne contient aucune traduction
agent-translate-unreadable = Impossible de lire la réponse
agent-translate-program-missing = { $program } est introuvable
agent-translate-launch-failed = Impossible de lancer { $program } : { $error }
agent-translate-failed = Échec de la commande { $program } : { $error }

agent-assistant-device-not-eligible = Apple Intelligence n’est pas disponible sur ce Mac.
agent-assistant-not-enabled = Apple Intelligence est désactivé. Activez-le dans Apple Intelligence et Siri, dans Réglages Système.
agent-assistant-not-ready = Apple Intelligence est en cours de préparation. Réessayez plus tard.
agent-assistant-unavailable = Apple Intelligence n’est pas disponible.

agent-explain-working = Explication…
agent-explain-continue = Continuer avec l’agent
agent-explain-unavailable =
    { $reason }
    Utilisez « Continuer avec l’agent » pour demander une explication à l’agent de droite.
agent-explain-failed = Impossible d’expliquer. { $error }
# Replaces list markers in the explanation; include a trailing space if the language uses one.
agent-explain-bullet = •{" "}
agent-explain-chat-prompt =
    Explique en français le passage suivant de cette page.

    { $quote }
