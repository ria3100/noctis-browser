spaces-personal = Personnel
spaces-main = Principal

spaces-new-tab = Nouvel onglet
spaces-new-space = Nouvel espace…
spaces-new-tab-in-space = Ouvrir un nouvel onglet dans cet espace
spaces-new-tab-in-named-space = Ouvrir un nouvel onglet dans « { $name } »
# VoiceOver label of a space heading; pressing it makes the space current.
spaces-header-accessibility = { $name }, espace
spaces-collapse = Réduire « { $name } »
spaces-expand = Développer « { $name } »
spaces-strip = Espaces
spaces-strip-item =
    { $mark ->
        [busy] { $name }, en cours
        [attention] { $name }, requiert votre attention
        [unread] { $name }, notifications non lues
       *[none] { $name }
    }
spaces-edit-menu = Modifier l’espace…
spaces-delete-menu = Supprimer l’espace…
spaces-run-recipe = Exécuter une recette

spaces-new-title = Nouvel espace
spaces-create = Créer
spaces-edit-title = Modifier l’espace
spaces-save = Enregistrer
spaces-cancel = Annuler
spaces-editor-description = Les espaces d’un même profil partagent les connexions (cookies), l’historique et les signets.
spaces-editor-name = Nom :
spaces-editor-name-placeholder = Travail
spaces-editor-key = Clé :
spaces-editor-key-note =
    Minuscules, chiffres, - et _.
    Utilisée pour le dossier de travail (~/.noctis/…) et, avec la clé du profil, pour NOCTIS_CONNECT_SPACE (profil/espace) des agents externes.
spaces-editor-key-taken = Un autre espace utilise déjà cette clé.
spaces-editor-key-folder-exists = Un dossier de travail avec cette clé existe déjà.
spaces-editor-icon = Icône :
spaces-editor-color = Couleur :

spaces-delete-last = Le dernier espace ne peut pas être supprimé
spaces-delete-title = Supprimer « { $name } » ?
spaces-delete-description = Les onglets de cet espace sont fermés, ses terminaux en cours sont quittés, et ses conversations et recettes sont supprimées. Le profil « { $profile } » est aussi supprimé, avec ses cookies, ses données de sites, son historique et ses signets. Le dossier de travail est conservé. Cette action est irréversible.
spaces-delete-description-keep-data = Les onglets de cet espace sont fermés, ses terminaux en cours sont quittés, et ses conversations et recettes sont supprimées. Les cookies, données de sites, historique et signets sont conservés, car d’autres espaces les partagent. Le dossier de travail est conservé. Cette action est irréversible.
spaces-delete = Supprimer

spaces-icon-person = Personne
spaces-icon-briefcase = Porte-documents
spaces-icon-house = Maison
spaces-icon-book = Livre
spaces-icon-graduationcap = École
spaces-icon-hammer = Marteau
spaces-icon-paintbrush = Pinceau
spaces-icon-flask = Fiole
spaces-icon-cart = Panier
spaces-icon-airplane = Avion
spaces-icon-gamecontroller = Jeu
spaces-icon-music-note = Musique
spaces-icon-heart = Cœur
spaces-icon-star = Étoile

spaces-color-blue = Bleu
spaces-color-purple = Violet
spaces-color-pink = Rose
spaces-color-red = Rouge
spaces-color-orange = Orange
spaces-color-yellow = Jaune
spaces-color-green = Vert
spaces-color-teal = Bleu-vert
spaces-color-gray = Gris
spaces-show-working-folder = Afficher le dossier de travail dans le Finder
spaces-working-folder-failed = Impossible de créer le dossier de travail
spaces-key-change-failed = Impossible de modifier la clé
spaces-key-change-folder-exists = Un élément existe déjà à l’emplacement { $path }, le dossier de travail n’a donc pas été renommé. La clé n’a pas été modifiée.
spaces-key-change-move-failed = Impossible de renommer le dossier de travail, la clé n’a donc pas été modifiée : { $error }
spaces-key-change-save-failed = Impossible d’enregistrer la modification : le dossier de travail a été remis en place et la clé n’a pas été modifiée : { $error }
spaces-key-change-restore-failed = Impossible d’enregistrer la modification et de remettre le dossier de travail en place. Il se trouve maintenant à { $path }. ({ $error })
spaces-space-in-profile = { $space } ({ $profile })
spaces-profile-label = Profil :
spaces-new-profile = Nouveau profil
spaces-profile-name-label = Nom du profil :
spaces-profile-key-label = Clé du profil :
spaces-profile-name-placeholder = Travail
spaces-profile-key-note =
    Minuscules, chiffres, - et _.
    Nomme le dossier qui regroupe les dossiers de travail de ses espaces (~/.noctis/…) et forme le début de NOCTIS_CONNECT_SPACE.
spaces-profile-key-taken = Un autre profil utilise déjà cette clé.
spaces-profile-key-folder-exists = Un dossier portant cette clé existe déjà dans ~/.noctis.
spaces-profile-edit-title = Modifier le profil
spaces-profile-editor-description = Espaces de ce profil : { $spaces }. Ils partagent les connexions (cookies), l’historique et les signets.
spaces-edit-profile-menu = Modifier le profil…
spaces-delete-profile-menu = Supprimer le profil…
spaces-profile-delete-last = Le dernier profil ne peut pas être supprimé
spaces-profile-delete-title = Supprimer le profil « { $name } » ?
spaces-profile-delete-description =
    { $count ->
        [one] L’espace { $spaces } est supprimé avec ses onglets, conversations et recettes, et ses terminaux en cours sont quittés.
       *[other] Les espaces { $spaces } sont supprimés avec leurs onglets, conversations et recettes, et leurs terminaux en cours sont quittés.
    } Les cookies, données de sites, historique et signets du profil sont aussi supprimés. Les dossiers de travail sont conservés. Cette action est irréversible.
