library-history = Historial
library-bookmarks = Marcadores
library-search-history = Buscar en el historial
library-search-bookmarks = Buscar en marcadores
library-column-title = Título
library-column-url = URL
library-column-time = Fecha
library-column-name = Nombre
library-open-in-new-tab = Abrir en una pestaña nueva
library-copy-url = Copiar URL
library-delete-from-history = Eliminar del historial
library-rename-row = Renombrar…
library-delete-from-bookmarks = Eliminar de marcadores
library-cancel = Cancelar

library-rename-bookmark = Renombrar marcador
library-rename = Renombrar

library-clear-history = Borrar historial…
library-clear-last-hour = La última hora
library-clear-today = Hoy
library-clear-today-yesterday = Hoy y ayer

library-import-title = Importar de otro navegador
library-import-message = Añade marcadores e historial (se omiten las URL que ya existen y se importan sin estructura de carpetas). No hace falta cerrar el otro navegador.
library-import-confirm = Importar
library-import-field-browser = Navegador:
library-import-field-items = Importar:
library-import-none = No hay navegadores de los que importar
library-import-none-message = No se han encontrado datos de Safari, de navegadores basados en Chromium (Chrome, Arc, Brave, Edge, Vivaldi, Opera) ni de navegadores basados en Firefox (Firefox, Zen).
library-import-browser-profile = { $browser } ({ $profile })
library-import-done = Importado de { $browser }
library-import-done-bookmarks =
    { $bookmarks ->
        [one] 1 marcador nuevo
       *[other] { $bookmarks } marcadores nuevos
    }
library-import-done-history =
    { $history ->
        [one] 1 elemento del historial
       *[other] { $history } elementos del historial
    }
library-import-done-both =
    { $bookmarks ->
        [one] 1 marcador nuevo
       *[other] { $bookmarks } marcadores nuevos
    }, { $history ->
        [one] 1 elemento del historial
       *[other] { $history } elementos del historial
    }
library-import-failed = No se ha podido importar
library-import-error-permission = macOS no ha permitido leer los datos de { $browser }. Permite el acceso a Noctis en Ajustes del Sistema > Privacidad y seguridad > Acceso total al disco y vuelve a intentarlo.
library-import-error-not-found = No se han encontrado los datos de { $browser }.
library-import-error-format = No se ha podido leer el formato de los datos de { $browser }.
library-import-error-read = No se han podido leer los datos de { $browser } ({ $error }).
library-import-error-database = No se ha podido leer la base de datos de { $browser } ({ $error }).
library-import-open-settings = Abrir Ajustes del Sistema
library-import-close = Cerrar
library-period-today = Hoy
library-period-yesterday = Ayer
library-period-week = Últimos 7 días
library-period-all = Todo el historial
library-group-by-site = Agrupar por sitio
# A site heading when history is grouped by site; count is the number of pages.
library-site-group = { $site } ({ $count })
library-delete-site-history = Eliminar todo el historial de este sitio…
library-delete-site-title = ¿Eliminar todo el historial de { $site }?
library-delete-site-message = Todas las páginas visitadas en este sitio y sus subdominios se eliminarán del historial. Esta acción no se puede deshacer.
library-delete-site = Eliminar
library-history-in-profile = Historial ({ $profile })
library-bookmarks-in-profile = Marcadores ({ $profile })
library-import-message-profiles = Añade marcadores e historial al perfil elegido (se omiten las URL que ya existen y se importan sin estructura de carpetas). No hace falta cerrar el otro navegador.
library-import-field-profile = Perfil:
