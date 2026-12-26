window-toolbar-address = Dirección
window-toolbar-navigation = Mostrar u ocultar pestañas, atrás, adelante, volver a cargar
window-toggle-tabs = Mostrar u ocultar pestañas
window-back = Atrás
window-forward = Adelante
window-reload = Volver a cargar
window-stop-loading = Detener la carga
window-agent = Agente
window-agent-open = Abrir el agente
window-agent-close = Cerrar el agente

window-new-tab-label = Nueva pestaña
window-more = Más
window-zoom = Zoom
window-zoom-out = Reducir
window-zoom-in = Ampliar
window-full-screen = Pantalla completa

window-address-placeholder = Buscar o introducir nombre de sitio web
window-address-placeholder-private = Navegación privada — Buscar o introducir nombre de sitio web
window-open-passwords = Abrir la app Contraseñas
window-translate = Traducir
window-ad-blocking = Bloqueo de anuncios
window-add-bookmark = Añadir marcador
window-secure-connection = Conexión segura
window-translate-page = Traducir página
window-translating = Traduciendo (haz clic para ver el original)
window-show-original = Mostrar original
window-blocker-off = Sin bloqueo en { $domain } (haz clic para bloquear)
window-blocker-on = Bloqueando anuncios y rastreadores en { $domain } (haz clic para detener)
window-popups-blocked = Ventanas emergentes bloqueadas en esta página
window-popups-open = Abrir { $url }
window-popups-always-allow = Permitir siempre ventanas emergentes en { $site }

# Inserted as { $what } into the site permission prompt, e.g. "example.com wants to use your camera".
window-permission-camera = la cámara
window-permission-microphone = el micrófono
window-permission-camera-and-microphone = la cámara y el micrófono
window-permission-location = tu ubicación

# File name for a PDF export of a page without a title.
window-pdf-default-name = Página

window-open-link-in-new-tab = Abrir enlace en una pestaña nueva
window-open-link-in-private-window = Abrir enlace en ventana privada
window-open-image-in-new-tab = Abrir imagen en una pestaña nueva

window-find-placeholder = Buscar en la página
window-find-previous = Buscar anterior (⇧⌘G)
window-find-next = Buscar siguiente (⌘G)
window-find-close = Cerrar (Esc)

window-search = Buscar
window-palette-placeholder = Buscar pestañas, comandos, marcadores e historial
window-palette-open-hint = ↩ Nueva pestaña   ⇧↩ Esta pestaña   ⌥↩ Split View   ⌘↩ Previsualización
window-palette-private = Privada
window-palette-tab = Pestaña · { $space }
window-palette-search = Buscar “{ $query }” en { $engine }
window-palette-open = Abrir { $url }
window-palette-ask =
    { $known ->
        [yes] Preguntar a { $agent } sobre esta página: { $query }
       *[no] Preguntar al agente sobre esta página: { $query }
    }
window-palette-terminal = Ejecutar «{ $command }» en un terminal nuevo

window-new-tab-page-placeholder = Buscar con { $engine } o introducir una URL
window-new-tab-page-add-shortcut = Añadir acceso directo
window-new-tab-page-edit-shortcut = Editar acceso directo
window-new-tab-page-edit-shortcut-menu = Editar acceso directo…
window-new-tab-page-delete = Eliminar
window-new-tab-page-done = OK
window-new-tab-page-cancel = Cancelar
window-new-tab-page-name = Nombre
window-new-tab-page-url = URL
window-new-tab-page-closed-tab = { $title }, { $time }
window-new-tab-page-recently-closed = Pestañas cerradas recientemente

window-ai-explain-selection-inline = Explicar la selección aquí
window-ai-explain-selection =
    { $known ->
        [yes] Pedir a { $agent } que explique la selección
       *[no] Pedir al agente que explique la selección
    }
# Sent to the agent as the user's message, followed by the quoted selection.
window-ai-explain-selection-prompt = Explica la siguiente parte de esta página.

window-peek-open-in-tab = Abrir en una pestaña
window-peek-close = Cerrar previsualización
window-peek-close-tooltip = Cerrar previsualización (Esc)
window-peek-link = Previsualizar enlace

# Device name in the responsive design mode menu, e.g. "iPad Air 11-inch".
window-responsive-device-size = { $model } de { $inches } pulgadas
window-responsive-rotate = Girar
window-responsive-scale = Escala de pantalla (devicePixelRatio)
window-responsive-iphone-user-agent = Agente de usuario de iPhone
window-responsive-done = OK
window-responsive-width = Anchura
window-responsive-height = Altura
window-responsive-custom = Personalizado

window-theme-system = Igual que el sistema
window-theme-light = Claro
window-theme-dark = Oscuro
window-translation-engine-system = Traducción de macOS (en el dispositivo)
window-translation-engine-claude = Claude Code
window-translation-engine-agy = Antigravity

window-split-divider = Anchura de Split View
window-split-with-current = Split View con la pestaña actual
window-tab-duplicate = Duplicar pestaña
window-tab-add-bookmark = Añadir marcador
window-tab-remove-bookmark = Eliminar marcador
window-sleep-tab = Suspender pestaña
window-agent-approval-title = Confirmación del agente
window-agent-approval-site = { $agent } quiere “{ $action }” en { $site }
window-agent-approval-risk = { $agent } quiere hacer esto: { $reason }
window-agent-approval-risk-site =
    { $agent } en { $site }
    Motivo: { $reason }
window-find-case-sensitive = Distinguir mayúsculas y minúsculas
window-find-not-found = No encontrado
window-copied-page-url = URL de la página copiada
window-copied-markdown-link = Enlace Markdown copiado
screenshot-select-hint = Arrastra para seleccionar un área. Pulsa Esc para cancelar.
screenshot-saved = Captura copiada y guardada en { $folder }
screenshot-copied = Captura copiada
screenshot-failed = No se ha podido hacer la captura
# File name of a screenshot; date and time come as 2026-12-19 and 16.40.12.
screenshot-file-name = Captura de pantalla { $date } a las { $time }
window-search-field-clear = Borrar
window-row-label = { $title }{ ", " }{ $detail }
window-ok = Aceptar
window-sheet-lines-count = { $count ->
    [one] { $count } elemento en total; desplázate para ver el resto
   *[other] { $count } elementos en total; desplázate para ver el resto
}
