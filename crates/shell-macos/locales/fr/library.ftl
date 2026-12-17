library-history = Historique
library-bookmarks = Signets
library-history-in-space = Historique ({ $space })
library-bookmarks-in-space = Signets ({ $space })
library-search-history = Rechercher dans l’historique
library-search-bookmarks = Rechercher dans les signets
library-column-title = Titre
library-column-url = URL
library-column-time = Date
library-column-name = Nom
library-open-in-new-tab = Ouvrir dans un nouvel onglet
library-copy-url = Copier l’URL
library-delete-from-history = Supprimer de l’historique
library-rename-row = Renommer…
library-delete-from-bookmarks = Supprimer des signets
library-cancel = Annuler

library-rename-bookmark = Renommer le signet
library-rename = Renommer

library-clear-history = Effacer l’historique…
library-clear-history-title = Effacer l’historique ?
library-clear-history-message = Supprime de l’historique les pages consultées pendant la période choisie.
library-clear-last-hour = La dernière heure
library-clear-today = Aujourd’hui
library-clear-today-yesterday = Aujourd’hui et hier
library-clear-all = Tout l’historique
library-clear = Effacer

library-downloads = Téléchargements
library-downloads-clear = Effacer
library-downloads-clear-tooltip = Retire de la liste les téléchargements terminés (les fichiers sont conservés)
# File name used when a download has no name of its own.
library-download-default-name = téléchargement
library-download-progress = { $completed } sur { $total }
library-download-cancel = Arrêter
library-download-show-in-finder = Afficher dans le Finder
library-download-failed = Échec
library-download-cancelled = Arrêté

library-import-title = Importer depuis un autre navigateur
library-import-message = Ajoute les signets et l’historique à l’espace choisi (les URL déjà présentes sont ignorées et les dossiers sont aplatis). Il n’est pas nécessaire de quitter l’autre navigateur.
library-import-confirm = Importer
library-import-field-browser = Navigateur :
library-import-field-items = Importer :
library-import-field-space = Espace :
library-import-none = Aucun navigateur disponible pour l’importation
library-import-none-message = Aucune donnée trouvée pour Safari, les navigateurs basés sur Chromium (Chrome, Arc, Brave, Edge, Vivaldi, Opera) ou ceux basés sur Firefox (Firefox, Zen).
library-import-browser-profile = { $browser } ({ $profile })
library-import-done = Importation depuis { $browser } terminée
library-import-done-bookmarks =
    { $bookmarks ->
        [one] { $bookmarks } nouveau signet
       *[other] { $bookmarks } nouveaux signets
    }
library-import-done-history =
    { $history ->
        [one] { $history } élément d’historique
       *[other] { $history } éléments d’historique
    }
library-import-done-both =
    { $bookmarks ->
        [one] { $bookmarks } nouveau signet
       *[other] { $bookmarks } nouveaux signets
    }, { $history ->
        [one] { $history } élément d’historique
       *[other] { $history } éléments d’historique
    }
library-import-failed = Importation impossible
library-import-error-permission = macOS n’a pas autorisé la lecture des données du navigateur { $browser }. Autorisez noctis dans Réglages Système > Confidentialité et sécurité > Accès complet au disque, puis réessayez.
library-import-error-not-found = Les données du navigateur { $browser } sont introuvables.
library-import-error-format = Le format des données du navigateur { $browser } n’a pas pu être lu.
library-import-error-read = Les données du navigateur { $browser } n’ont pas pu être lues ({ $error }).
library-import-error-database = La base de données du navigateur { $browser } n’a pas pu être lue ({ $error }).
library-import-open-settings = Ouvrir Réglages Système
library-import-close = Fermer
