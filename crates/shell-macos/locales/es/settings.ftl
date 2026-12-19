settings-title = Ajustes
settings-window-title = Ajustes - { $pane }
settings-close = Cerrar Ajustes
settings-close-tooltip = Cerrar Ajustes (Esc)

settings-pane-general = General
settings-pane-appearance = Apariencia
settings-pane-tabs = Pestañas
settings-pane-agent = Agente
settings-pane-privacy = Privacidad
settings-pane-extensions = Extensiones
settings-pane-site-permissions = Permisos de sitios

settings-language = Idioma
settings-language-description = Se aplica al reiniciar noctis. Es el mismo ajuste que Idioma y región en Ajustes del Sistema.
settings-language-system = Igual que el sistema
settings-language-restart-title = Reinicia para aplicar el nuevo idioma
settings-language-restart = Reiniciar

settings-search = Búsqueda
settings-search-engine = Buscador
settings-search-engine-description = Se usa cuando escribes en la barra de direcciones algo que no es una URL
settings-translation = Traducción
settings-page-translation = Traducción de páginas
settings-page-translation-description = Si eliges un agente, traducirá su modelo ligero (las ventanas privadas usan la traducción de macOS)

settings-theme = Tema
settings-theme-description = Las ventanas privadas siempre son oscuras
settings-sidebar-widgets = Widgets de la barra lateral
settings-clock = Reloj

settings-tab-sleep = Suspender las pestañas sin usar
settings-tab-sleep-description = Cierra las páginas de las pestañas que no se muestran durante este tiempo para liberar memoria (se vuelven a cargar al mostrarlas). Las pestañas que reproducen audio, usan la cámara, el micrófono o la pantalla compartida, o están en imagen dentro de imagen no se suspenden
settings-tab-sleep-never = Nunca
settings-tab-sleep-minutes = { $minutes } minutos
settings-tab-sleep-hours = { $hours ->
    [one] 1 hora
   *[other] { $hours } horas
}
settings-new-tab = Nueva pestaña
settings-new-tab-terminal = Abrir el terminal
settings-new-tab-terminal-description = Al abrir una pestaña nueva, también se abre el terminal inferior en ella
settings-new-tab-agent = Abrir el agente
settings-new-tab-agent-description = Al abrir una pestaña nueva, también se abre la columna del agente en ella (salvo en ventanas privadas)

settings-content-blocking = Bloquear anuncios y rastreadores
settings-content-blocking-description = Detiene anuncios y rastreadores y oculta los avisos de consentimiento de cookies (usa las listas EasyList, EasyPrivacy, EasyList Cookie y AdGuard Japanese, que se descargan de nuevo cada 4 días). Desactívalo para un sitio con el botón del escudo de la barra de direcciones.
settings-browsing-data = Datos de navegación
settings-cache = Caché
settings-site-data = Cookies y datos de sitios
settings-site-data-description = Cierra la sesión en los sitios
settings-clear = Borrar…
settings-development = Desarrollo
settings-use-terminal = Usar el terminal
settings-use-terminal-description = Permite abrir un terminal en la parte inferior de la ventana
settings-use-terminal-description-closing = Permite abrir un terminal en la parte inferior de la ventana. Los terminales abiertos se cerrarán al cerrar Ajustes
settings-close-window-shortcut = Cerrar ventanas con ⇧⌘W
settings-close-window-shortcut-description = Si está desactivado, ⇧⌘W no hace nada, para no cerrar una ventana por error. Archivo > Cerrar ventana sigue funcionando.
settings-tour = Guía
settings-tour-description = La introducción que se muestra en el primer inicio
settings-tour-show = Mostrar la guía…
settings-default-browser = Navegador predeterminado
settings-default-browser-description = Abre en noctis los enlaces de otras apps
settings-default-browser-is-default = noctis es tu navegador predeterminado
settings-default-browser-make = Establecer como predeterminado…
settings-page-zoom = Zoom de página
settings-default-zoom = Zoom predeterminado
settings-default-zoom-description = Zoom de las páginas sin zoom propio. Al hacer zoom en una página, se recuerda para ese sitio (excepto en ventanas privadas)
settings-site-zoom-reset = Restablecer
settings-terminal = Terminal
settings-terminal-theme = Tema
settings-terminal-theme-description = Colores y fondo del terminal. Estos ajustes prevalecen sobre tu configuración de Ghostty (~/.config/ghostty/config)
settings-terminal-theme-dark = Oscuro
settings-terminal-theme-light = Claro
settings-terminal-theme-system = Igual que el sistema
settings-terminal-theme-name = Tema de Ghostty
settings-terminal-theme-name-description = Un nombre de tema como “Nord”, o “light:A,dark:B” para ambos
settings-terminal-font = Tipo de letra
settings-terminal-font-size = Tamaño de letra
settings-terminal-scrollback = Historial de desplazamiento
settings-terminal-scrollback-description = Memoria para las líneas que salen de la vista
settings-terminal-option-as-meta = Usar Opción como Meta
settings-terminal-option-as-meta-description = Las combinaciones con Opción envían Meta (Esc) en lugar de escribir caracteres especiales
settings-terminal-notify = Notificar cuando terminen comandos largos
settings-terminal-notify-description = Muestra una notificación cuando un comando que tardó un rato termina mientras no estás mirando
settings-terminal-from-ghostty = Configuración de Ghostty
settings-terminal-points = { $size } pt
settings-terminal-megabytes = { $size } MB
settings-agent-confirm = Acciones que confirmar
settings-agent-confirm-description = Las acciones difíciles de deshacer (pulsar botones como Comprar o Eliminar, enviar formularios, enviar solicitudes con cookies, scripts que leen cookies o almacenamiento) siempre se confirman
settings-agent-confirm-site = La primera vez en cada sitio
settings-agent-confirm-risky = Solo las difíciles de deshacer
settings-search-suggestions = Sugerencias del buscador
settings-search-suggestions-description = Envía lo que escribes en la barra de direcciones al buscador para mostrar sus sugerencias (Google, DuckDuckGo y Brave Search). Nunca en ventanas privadas
settings-terminal-prevent-sleep = Evitar el reposo durante la ejecución
settings-terminal-prevent-sleep-description = Mantiene el Mac activo mientras un terminal ejecuta un comando o un agente está trabajando. La pantalla puede apagarse igualmente.
