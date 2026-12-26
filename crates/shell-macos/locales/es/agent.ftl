agent-external = Agente externo
agent-cancel = Cancelar
agent-list-separator = {", "}
agent-not-found = No se ha encontrado { $agent } ({ $program }). Instálalo, inicia sesión y vuelve a enviar.
agent-summarize-prompt = Resume esta página.

agent-chat-picker = Agente
agent-chat-new = Nuevo agente
agent-chat-more = Más
agent-chat-hidden-tabs = Pestañas ocultas
agent-chat-hidden-tabs-header = { $count ->
        [one] 1 pestaña oculta
       *[other] { $count } pestañas ocultas
    }
agent-chat-show-hidden-tab = Mostrar en la barra lateral
agent-chat-width = Anchura del agente
agent-chat-message = Mensaje
agent-chat-message-placeholder = Mensaje
agent-chat-external-placeholder = Da instrucciones desde el agente externo
agent-chat-send = Enviar
agent-chat-send-tooltip = Enviar (Intro)
agent-chat-stop = Detener
agent-chat-attach = Adjuntar pestaña
agent-chat-attach-none = No hay pestañas para adjuntar
agent-chat-detach = Quitar adjunto
agent-chat-detach-tooltip = { $title } (haz clic para quitar)
agent-chat-compare-header = Pestaña para comparar con la actual
agent-chat-compare-none = No hay pestañas para comparar
agent-chat-external-session = Conexión de agente externo
agent-chat-connect-external = Conectar desde agente externo…
agent-chat-subtitle-model = { $agent } · { $model }
agent-chat-copy-command = Copiar comando de conexión (Claude Code)
agent-chat-copy-config = Copiar ajustes de conexión (MCP JSON)
agent-chat-model = Modelo
agent-chat-effort = Nivel de razonamiento
agent-chat-effort-low = Bajo
agent-chat-effort-medium = Medio
agent-chat-effort-high = Alto
agent-chat-default-choice = Por omisión
agent-chat-delegate = Dejar que Haiku maneje el navegador
agent-chat-delegate-tooltip = La conversación sigue en el modelo elegido; las acciones en la página se delegan a un subagente Haiku
agent-chat-save-recipe = Crear receta a partir de la conversación…
agent-chat-auto-approve = No confirmar acciones en la página
agent-chat-clear = Borrar conversación (/clear)
agent-chat-delete = Eliminar agente
agent-chat-external-intro =
    Permite que un agente que se ejecuta fuera de Noctis (como la CLI de Claude Code) lea y maneje las pestañas de “{ $space }”. Los demás espacios no se tocan.

    Copia el comando o los ajustes de conexión desde “…” arriba a la derecha y ejecútalo en Terminal o pégalos en los ajustes de tu cliente MCP. El agente solo puede conectarse mientras Noctis esté abierto. Las confirmaciones y el registro de acciones aparecen en este agente. Para cortar la conexión, elimina este agente.
agent-chat-intro = { $agent } puede leer y manejar las pestañas de “{ $space }”. Los demás espacios no se tocan.
agent-chat-start = Envía un mensaje para iniciar un agente de Claude Code en este espacio. También puedes elegir un agente con el botón de arriba a la derecha.
agent-chat-typing = Esperando respuesta
agent-chat-prompt-settings = Editar peticiones rápidas

agent-notice-denied = Noctis ha rechazado { $tool } (no se permiten acciones fuera del navegador)
agent-notice-interrupted = Se ha detenido el agente porque has usado una pestaña que estaba manejando. Envía un mensaje para continuar.

agent-approval-once = { $agent } quiere hacer lo siguiente. Revísalo antes de permitirlo.
agent-approval-reason-label = Motivo
agent-approval-site = { $agent } quiere usar “{ $action }” en este sitio
# Subject of the confirmations above when the agent's name is unknown.
agent-name-unknown = El agente
agent-approval-allow-once = Permitir una vez
agent-approval-allow-site = Permitir en este sitio
agent-approval-read-in-column = Leer en la columna del agente
agent-approval-allowed-once = Permitido (solo esta vez)
agent-approval-allowed-site = Permitido (puedes revocarlo en Permisos de sitios)
agent-approval-deny = No permitir
agent-approval-denied = No permitido
agent-approval-show-tab = Mostrar pestaña

agent-risk-password-input = Escribir en un campo de contraseña
agent-risk-card-input = Introducir datos de tarjeta
agent-risk-password-form = Enviar un formulario con contraseña
agent-risk-card-form = Enviar un formulario con datos de tarjeta
agent-risk-form = Enviar el formulario “{ $label }” (puede ser irreversible, como una compra o un borrado)
agent-risk-button = Pulsar “{ $label }” (puede ser irreversible, como una compra o un borrado)
agent-risk-frame = Hacer clic o pulsar Intro dentro de un marco incrustado cuyo contenido no se pudo comprobar
agent-risk-fetch = Enviar una petición { $method } con cookies ({ $url })
agent-risk-fetch-body = { $length ->
        [one] Contenido (1 carácter):
       *[other] Contenido ({ $length } caracteres):
    }
agent-risk-fetch-headers = { $count ->
        [one] Encabezado añadido por el agente:
       *[other] Encabezados añadidos por el agente ({ $count }):
    }
agent-risk-fetch-redirect = Seguir una redirección de esta petición, cuyo destino no se conoce de antemano
agent-risk-upload = Pasar archivos de la carpeta de trabajo a la página ({ $files })
agent-risk-recipient = Destinatario: { $origin }
agent-risk-in-frame = Dentro de un marco de { $frame } incrustado en { $page }
agent-risk-devtools = Ejecutar el comando { $method } del inspector web (puede leer y escribir cookies y datos guardados, ejecutar scripts o interceptar solicitudes)
agent-risk-devtools-params = { $length ->
        [one] Parámetros (1 carácter):
       *[other] Parámetros ({ $length } caracteres):
    }
agent-risk-script = Ejecutar un script que puede leer cookies y datos guardados, comunicarse con otros sitios, o pulsar botones y enviar formularios
agent-risk-script-first = Ejecutar un script en { $site } (si lo permites, esta conversación podrá seguir ejecutando scripts en este sitio sin preguntar, salvo los que siempre se confirman)
agent-risk-dialog-confirm = Responder Aceptar a la pregunta de la página «{ $message }»
agent-risk-dialog-prompt = Escribir «{ $text }» en la solicitud de la página «{ $message }» y responder Aceptar
agent-risk-script-code = { $length ->
        [one] Script (1 carácter):
       *[other] Script ({ $length } caracteres):
    }
agent-risk-network-mock = Cambiar las solicitudes o respuestas de las URL que coinciden con { $url } (se aplica en todos los sitios que visite la pestaña)
agent-risk-mock-only-method = Solo solicitudes { $method }
agent-risk-mock-only-body = Solo solicitudes cuyo cuerpo coincide con { $pattern }
agent-risk-mock-response-stage = Después de que responda el servidor, sustituyendo la respuesta real
agent-risk-mock-fail = Hacerlas fallar con un error de red ({ $error })
agent-risk-mock-status = Responder con el estado { $status }
agent-risk-mock-content-type = Tipo de contenido: { $kind }
agent-risk-mock-response-headers = Encabezados de respuesta:
agent-risk-mock-response-body = Cuerpo de la respuesta (la página lo recibe como si lo enviara el sitio):
agent-risk-mock-file = Responder con el contenido de { $path } de la carpeta de trabajo, que recibe la página
agent-risk-mock-redirect = Enviarlas a { $url } en su lugar
agent-risk-mock-method = Cambiar su método a { $method }
agent-risk-mock-headers = Establecer estos encabezados de solicitud:
agent-risk-mock-body = Sustituir el cuerpo de la solicitud por:
agent-risk-extra-headers = Añadir estos encabezados a cada solicitud en todos los sitios que visite la pestaña, hasta que se quiten:
agent-upload-screenshot = la última captura de pantalla, de “{ $title }” ({ $url })
agent-risk-upload-screenshot = Pasar { $source } a la página como { $name }
agent-risk-init-script = Ejecutar este script antes que los scripts de la página en todas las páginas y todos los sitios que abra la pestaña a partir de ahora, hasta que se elimine
agent-risk-text-replace = Reemplazar texto en esta página y en todas las páginas que abra la pestaña a partir de ahora, hasta que se detenga:
agent-risk-text-replace-pair = «{ $from }» → «{ $to }»
agent-risk-file-page = Actuar en un archivo de este Mac ({ $url }), al que no se aplican los permisos de sitios
agent-risk-file-read = Leer un archivo de este Mac ({ $url }), al que no se aplican los permisos de sitios
agent-risk-file-frames =
    { $count ->
        [one] También incluye un archivo que se muestra en un marco de esta página:
       *[other] También incluye { $count } archivos que se muestran en marcos de esta página:
    }
agent-risk-frames-unchecked = No se han podido comprobar todos los marcos de esta página, por lo que puede mostrar también otros archivos
agent-risk-unknown-page = Actuar en una página sin sitio ({ $url }), a la que no se aplican los permisos de sitios
agent-risk-cookies-read = Leer las cookies de { $site } (incluidas las de inicio de sesión)
agent-risk-cookies-change = Cambiar las cookies de { $site }
agent-risk-heap-snapshot = Guardar una instantánea de la memoria de la página en la carpeta de trabajo (puede contener datos de la página)

agent-tool-list-tabs = Listar pestañas
agent-tool-page-snapshot = Leer la estructura de la página
agent-tool-page-text = Leer el texto de la página
agent-tool-page-selection = Leer el texto seleccionado
agent-tool-page-screenshot = Hacer una captura de pantalla
agent-tool-search-history = Buscar en el historial
agent-tool-list-bookmarks = Ver marcadores
agent-tool-click = Hacer clic
agent-tool-type = Escribir
agent-tool-press-key = Pulsar una tecla
agent-tool-select-option = Seleccionar
agent-tool-scroll = Desplazar
agent-tool-wait-for = Esperar
agent-tool-navigate = Abrir una página
agent-tool-back = Ir atrás
agent-tool-forward = Ir adelante
agent-tool-reload = Volver a cargar
agent-tool-open-tab = Abrir una pestaña
agent-tool-close-tab = Cerrar una pestaña
agent-tool-fetch = Enviar una petición al sitio
agent-tool-upload-file = Pasar un archivo
agent-tool-batch = Ejecutar varias acciones
agent-tool-devtools-command = Comando del inspector web
agent-tool-network-mock = Simular peticiones de red
agent-tool-har-export = Guardar el tráfico de red como HAR
agent-tool-emulate = Emular un dispositivo
agent-tool-hover = Pasar el puntero
agent-tool-drag = Arrastrar
agent-tool-upload-image = Pasar una imagen
agent-tool-network-response = Leer detalles de red
agent-tool-devtools-events = Leer eventos del inspector web
agent-tool-performance = Medir el rendimiento
agent-tool-cookies = Usar cookies
agent-tool-run = Ejecutar un programa
agent-tool-flow-start = Empezar a grabar un flujo
agent-tool-flow-save = Guardar un flujo
agent-tool-flow-list = Ver flujos
agent-tool-flow-run = Ejecutar un flujo
agent-tool-gif-creator = Grabar un GIF
agent-tool-browser-config = Ver ajustes del navegador
agent-tool-delegate = Dejar que Haiku maneje el navegador

agent-prompts = Peticiones rápidas
agent-prompts-row-description = { $text } ({ $target }, { $delivery })
agent-prompts-add = Añadir petición
agent-prompts-add-description = Elige un nombre, la petición, las pestañas que se adjuntan y cómo enviarla, y se añadirá un botón.
agent-prompts-add-button = Añadir…
agent-prompts-move-up = Subir
agent-prompts-move-down = Bajar
agent-prompts-edit-button = Editar…
agent-prompts-delete = Eliminar
agent-prompts-delete-ask = Eliminar…
agent-prompts-delete-title = ¿Eliminar “{ $name }”?
agent-prompts-delete-message = Su botón se quitará de la columna del agente.
agent-prompts-add-title = Añadir petición
agent-prompts-add-confirm = Añadir
agent-prompts-edit-title = Editar petición
agent-prompts-save = Guardar
agent-prompts-editor-message = Al hacer clic en el botón, la petición se pasa al agente junto con las pestañas indicadas.
agent-prompts-name-label = Nombre:
agent-prompts-text-label = Petición:
agent-prompts-target-label = Pestañas:
agent-prompts-delivery-label = Acción:
agent-prompts-name-placeholder = Comparar pestañas
agent-prompts-text-placeholder = Compara las dos páginas adjuntas y resume las diferencias en una tabla.

agent-prompt-target-page = Página actual
agent-prompt-target-page-and-other = Página actual y otra pestaña
agent-prompt-target-space-tabs = Todas las pestañas del espacio
agent-prompt-target-none = Ninguna
agent-prompt-delivery-send = Enviar de inmediato
agent-prompt-delivery-insert = Poner en el campo de mensaje

# Default quick prompts, created in the UI language. The texts ask for the answer in this language.
agent-prompt-default-summarize-name = Resumir esta página
agent-prompt-default-summarize-text = Resume los puntos clave de esta página en 3 a 5 líneas. Escribe el resumen en español aunque la página esté en otro idioma.
agent-prompt-default-explain-name = Explicar de forma sencilla
agent-prompt-default-explain-text = Explica en español el contenido de esta página para que lo entienda alguien sin conocimientos previos, aclarando los términos técnicos.
agent-prompt-default-compare-name = Comparar pestañas
agent-prompt-default-compare-text = Compara las dos páginas adjuntas y resume en una tabla, en español, lo que tienen en común y en qué se diferencian.

agent-clients = Agentes externos
agent-clients-allow-connections = Permitir conexiones de agentes
agent-clients-allow-connections-description = Si está desactivado, los agentes externos no pueden conectarse: agentes en el terminal, programas registrados abajo y los que usan ajustes de conexión copiados. No afecta a los agentes de la columna de agente.
agent-clients-allow-connections-note = Si está desactivado, los agentes externos no pueden conectarse. No afecta a los agentes de la columna de agente.
agent-clients-default-space = Espacio para agentes externos
agent-clients-default-space-description = Los agentes externos se conectan a este espacio, salvo que su entorno indique otro (ver abajo). Mientras no se elija uno, la primera conexión te permite elegirlo o crear un espacio para agentes. Se pregunta una vez por cada programa y espacio.
agent-clients-connect-space = Espacio por proyecto
agent-clients-connect-space-description = Para conectar un proyecto a otro espacio, indícalo en el entorno del agente.
agent-clients-create-on-connect = { $space } - Se crea al conectar
agent-clients-registered = Registrado en { $file }.
agent-clients-registered-status = Registrado
agent-clients-unregister = Anular registro
agent-clients-registered-elsewhere = Hay un Noctis de otra ubicación registrado en { $file }.
agent-clients-reregister = Volver a registrar…
agent-clients-not-registered = Registra Noctis en { $file }.
agent-clients-register = Registrar…
agent-clients-test-build = No está disponible en una versión de prueba, para que los ajustes de tus agentes no cambien.
agent-clients-unknown-space = Espacio desconocido
agent-clients-approved = { $name } ({ $space })
agent-clients-revoke = Revocar…
agent-clients-change-failed = No se han podido cambiar los ajustes de { $client }
agent-clients-registered-title = Noctis se ha registrado en { $client }
agent-clients-registered-message = Vuelve a iniciar { $client } para usarlo: las sesiones que ya están abiertas no cargan los servidores MCP añadidos. La primera vez que se conecte, se te preguntará si permites la conexión y a qué espacio conectarse.
agent-clients-revoke-title = ¿Revocar el permiso de conexión de “{ $name }”?
agent-clients-revoke-message = Si está conectado, se desconectará. El registro de la conversación se conserva. Se te volverá a preguntar la próxima vez que se conecte.
agent-clients-more = Más
agent-clients-show-content = Mostrar el contenido añadido…
agent-clients-show-in-finder = Mostrar en el Finder
agent-clients-confirm-title = ¿Registrar Noctis en { $client }?
agent-clients-confirm-command = Noctis ejecuta este comando:
agent-clients-confirm-file = Se añade esto a { $file }:
agent-clients-content-title = Añadido a { $client }
agent-clients-copy = Copiar
agent-clients-close = Cerrar
agent-clients-manual-command = Ejecuta este comando en Terminal y vuelve a abrir { $client }.
agent-clients-manual-file = Añade esto a mano a { $file } (por ejemplo, dentro del objeto de ajustes existente) y vuelve a abrir { $client }.

agent-client-connect-title = “{ $name }” quiere conectarse a Noctis
agent-client-connect-message =
    { $path }

    Si lo permites, podrá leer y manejar las pestañas del espacio «{ $space }» (las confirmaciones de acciones seguirán apareciendo en la columna del agente).
agent-client-connect-choose-message =
    { $path }

    Si lo permites, podrá leer y manejar las pestañas del espacio que elijas (las confirmaciones de acciones seguirán apareciendo en la columna del agente).
agent-client-use-space = Usar «{ $space }»
agent-client-create-space = Crear un espacio para agentes ({ $space })
agent-client-create-space-note = Los separa de tus propias pestañas. Los inicios de sesión se comparten con los demás espacios del mismo perfil.
agent-client-space-failed-title = «{ $name }» no se ha conectado
agent-client-space-failed-message = No se ha podido crear ni guardar el espacio de la conexión. Vuelve a conectar para elegir de nuevo.
agent-client-changed-message = El programa o los espacios han cambiado mientras elegías. Vuelve a conectar para elegir de nuevo.
agent-client-create-connect-message =
    { $path }

    Se creará un espacio para agentes ({ $space }) en «{ $profile }» y se conectará a él. Si lo permites, podrá leer y manejar las pestañas de ese espacio (las confirmaciones de acciones seguirán apareciendo en la columna del agente). Los inicios de sesión se comparten con los demás espacios de «{ $profile }».
agent-client-create-allow = Crear y permitir
agent-client-allow = Permitir
agent-client-deny = No permitir
agent-client-bridge-missing = No se ha encontrado noctis-agent
agent-client-claude-missing = No se ha encontrado el comando claude (instala Claude Code)
agent-client-home-missing = HOME no está definido
agent-client-unreadable = No se ha podido leer { $file } (no se ha modificado)

agent-translate-no-translation = La respuesta no contiene ninguna traducción
agent-translate-unreadable = No se ha podido leer la respuesta
agent-translate-program-missing = No se ha encontrado { $program }
agent-translate-launch-failed = No se ha podido iniciar { $program }: { $error }
agent-translate-failed = Error de { $program }: { $error }

agent-assistant-device-not-eligible = Apple Intelligence no está disponible en este Mac.
agent-assistant-not-enabled = Apple Intelligence está desactivado. Actívalo en Apple Intelligence y Siri, en Ajustes del Sistema.
agent-assistant-not-ready = Apple Intelligence se está preparando. Inténtalo de nuevo más tarde.
agent-assistant-unavailable = Apple Intelligence no está disponible.

agent-explain-working = Explicando…
agent-explain-continue = Seguir con el agente
agent-explain-unavailable =
    { $reason }
    Usa “Seguir con el agente” para pedir al agente de la derecha que lo explique.
agent-explain-failed = No se ha podido explicar. { $error }
# Replaces list markers in the explanation; include a trailing space if the language uses one.
agent-explain-bullet = •{" "}
agent-explain-chat-prompt =
    Explica la siguiente parte de esta página.

    { $quote }
