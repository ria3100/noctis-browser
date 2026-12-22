library-history = Historique
library-bookmarks = Signets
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
library-clear-last-hour = La dernière heure
library-clear-today = Aujourd’hui
library-clear-today-yesterday = Aujourd’hui et hier

library-import-title = Importer depuis un autre navigateur
library-import-message = Ajoute les signets et l’historique (les URL déjà présentes sont ignorées et les dossiers sont aplatis). Il n’est pas nécessaire de quitter l’autre navigateur.
library-import-confirm = Importer
library-import-field-browser = Navigateur :
library-import-field-items = Importer :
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
library-import-error-permission = macOS n’a pas autorisé la lecture des données du navigateur { $browser }. Autorisez Noctis dans Réglages Système > Confidentialité et sécurité > Accès complet au disque, puis réessayez.
library-import-error-not-found = Les données du navigateur { $browser } sont introuvables.
library-import-error-format = Le format des données du navigateur { $browser } n’a pas pu être lu.
library-import-error-read = Les données du navigateur { $browser } n’ont pas pu être lues ({ $error }).
library-import-error-database = La base de données du navigateur { $browser } n’a pas pu être lue ({ $error }).
library-import-open-settings = Ouvrir Réglages Système
library-import-close = Fermer
library-period-today = Aujourd’hui
library-period-yesterday = Hier
library-period-week = 7 derniers jours
library-period-all = Tout l’historique
library-group-by-site = Regrouper par site
# A site heading when history is grouped by site; count is the number of pages.
library-site-group = { $site } ({ $count })
library-delete-site-history = Supprimer tout l’historique de ce site…
library-delete-site-title = Supprimer tout l’historique de { $site } ?
library-delete-site-message = Toutes les pages visitées sur ce site et ses sous-domaines seront supprimées de l’historique. Cette action est irréversible.
library-delete-site = Supprimer
library-history-in-profile = Historique ({ $profile })
library-bookmarks-in-profile = Signets ({ $profile })
library-import-message-profiles = Ajoute les signets et l’historique au profil choisi (les URL déjà présentes sont ignorées et les dossiers sont aplatis). Il n’est pas nécessaire de quitter l’autre navigateur.
library-import-field-profile = Profil :
