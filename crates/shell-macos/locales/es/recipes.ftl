recipes-heading = Recetas
recipes-add = Añadir una receta
recipes-add-description = Guarda una petición, un espacio y un agente para volver a ejecutarlos en cualquier momento. Las recetas también pueden ejecutarse a una hora fija (solo mientras Noctis esté abierto). También puedes crear una con “Crear receta a partir de la conversación…” en el menú “…” de la columna del agente.
recipes-add-button = Añadir…
recipes-run = Ejecutar
recipes-run-ask = Ejecutar…
recipes-edit = Editar…
recipes-delete = Eliminar
recipes-delete-ask = Eliminar…
recipes-delete-title = ¿Eliminar “{ $name }”?
recipes-delete-message = También se detendrán las ejecuciones programadas de esta receta.
recipes-space-removed = (Espacio eliminado)
recipes-summary = { $space } · { $agent }
recipes-summary-scheduled = { $space } · { $agent } · { $schedule }

recipes-schedule-never = Nunca
recipes-schedule-daily = Cada día
recipes-schedule-weekly = Cada semana
recipes-schedule-every =
    { $hours ->
        [one] Cada hora
       *[other] Cada { $hours } horas
    }
recipes-schedule-daily-at = Cada día a las { $time }
recipes-schedule-weekly-at = Cada { $weekday } a las { $time }
recipes-hour = { $hour } h
recipes-minute = { $minute } min

recipes-add-title = Añadir receta
recipes-add-confirm = Añadir
recipes-edit-title = Editar receta
recipes-save = Guardar
recipes-from-conversation-title = Guardar conversación como receta
recipes-cancel = Cancelar
# {{name}} and {{name=default}} are syntax the user types; keep them as is.
recipes-editor-message = Escribe {"{{"}nombre{"}}"} o {"{{"}nombre=valor{"}}"} en la petición para que se te pida un valor al ejecutar la receta (las ejecuciones programadas usan el valor por omisión). El día y la hora se usan cuando la repetición es “Cada día” o “Cada semana”.
recipes-name-placeholder = Resumen de noticias matinal
recipes-prompt-placeholder = Busca 5 noticias de hoy sobre {"{{"}tema=Rust{"}}"} y resume los puntos clave.
recipes-field-name = Nombre:
recipes-field-prompt = Petición:
recipes-field-space = Espacio:
recipes-field-agent = Agente:
recipes-field-schedule = Repetir:
recipes-field-weekday = Día:
recipes-field-time = Hora:

recipes-variables-title = Ejecutar la receta “{ $name }”
recipes-variables-message = Introduce los valores que se insertarán en la petición.
recipes-variable-label = { $name }:

recipes-notification-title = Receta “{ $name }”
recipes-notification-approval = Esperando a que apruebes una acción. Haz clic para abrir la conversación.
recipes-notification-unconfirmed = Se detuvo porque la acción no se confirmó en una hora. Haz clic para abrir la conversación.
recipes-notification-finished = Ha terminado la receta “{ $name }”
recipes-notification-open = Haz clic para abrir la conversación.

recipes-menu-none = No hay recetas
recipes-menu-manage = Gestionar recetas…
recipes-run-failed = No se puede ejecutar la receta
recipes-run-failed-message = No se ha encontrado el espacio de la receta o no se ha podido iniciar el agente.
