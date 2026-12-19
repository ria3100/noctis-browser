recipes-heading = Recettes
recipes-add = Ajouter une recette
recipes-add-description = Enregistre une demande, un espace et un agent pour les relancer à tout moment. Les recettes peuvent aussi s’exécuter à heure fixe (uniquement lorsque noctis est ouvert). Vous pouvez aussi en créer une avec « Créer une recette à partir de la conversation… » dans le menu « … » de la colonne de l’agent.
recipes-add-button = Ajouter…
recipes-run = Exécuter
recipes-run-ask = Exécuter…
recipes-edit = Modifier…
recipes-delete = Supprimer
recipes-delete-ask = Supprimer…
recipes-delete-title = Supprimer « { $name } » ?
recipes-delete-message = Les exécutions programmées de cette recette s’arrêtent aussi.
recipes-space-removed = (Espace supprimé)
recipes-summary = { $space } · { $agent }
recipes-summary-scheduled = { $space } · { $agent } · { $schedule }

recipes-schedule-never = Jamais
recipes-schedule-daily = Tous les jours
recipes-schedule-weekly = Toutes les semaines
recipes-schedule-every =
    { $hours ->
        [one] Toutes les heures
       *[other] Toutes les { $hours } heures
    }
recipes-schedule-daily-at = Tous les jours à { $time }
recipes-schedule-weekly-at = Chaque { $weekday } à { $time }
recipes-hour = { $hour } h
recipes-minute = { $minute } min

recipes-add-title = Ajouter une recette
recipes-add-confirm = Ajouter
recipes-edit-title = Modifier la recette
recipes-save = Enregistrer
recipes-from-conversation-title = Enregistrer la conversation comme recette
recipes-cancel = Annuler
# {{name}} and {{name=default}} are syntax the user types; keep them as is.
recipes-editor-message = Écrivez {"{{"}nom{"}}"} ou {"{{"}nom=défaut{"}}"} dans la demande pour qu’une valeur vous soit demandée à l’exécution de la recette (les exécutions planifiées utilisent la valeur par défaut). Le jour et l’heure s’appliquent lorsque la répétition est Tous les jours ou Toutes les semaines.
recipes-name-placeholder = Résumé de l’actualité du matin
recipes-prompt-placeholder = Trouve 5 actualités du jour sur {"{{"}sujet=Rust{"}}"} et résume les points clés en français.
recipes-field-name = Nom :
recipes-field-prompt = Demande :
recipes-field-space = Espace :
recipes-field-agent = Agent :
recipes-field-schedule = Répétition :
recipes-field-weekday = Jour :
recipes-field-time = Heure :

recipes-variables-title = Exécuter la recette « { $name } »
recipes-variables-message = Saisissez les valeurs à insérer dans la demande.
recipes-variable-label = { $name } :

recipes-notification-title = Recette « { $name } »
recipes-notification-approval = Une action attend votre approbation. Cliquez pour ouvrir la conversation.
recipes-notification-unconfirmed = Interrompu, car l’action n’a pas été confirmée dans l’heure. Cliquez pour ouvrir la conversation.
recipes-notification-finished = Recette « { $name } » terminée
recipes-notification-open = Cliquez pour ouvrir la conversation.

recipes-menu-none = Aucune recette
recipes-menu-manage = Gérer les recettes…
recipes-run-failed = Impossible d’exécuter la recette
recipes-run-failed-message = L’espace de la recette est introuvable ou l’agent n’a pas pu être lancé.
