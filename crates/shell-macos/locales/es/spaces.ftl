spaces-personal = Personal
spaces-main = Principal

spaces-new-tab = Nueva pestaña
spaces-new-space = Nuevo espacio…
spaces-new-tab-in-space = Abrir una pestaña nueva en este espacio
spaces-new-tab-in-named-space = Abrir una pestaña nueva en “{ $name }”
# VoiceOver label of a space heading; pressing it makes the space current.
spaces-header-accessibility = { $name }, espacio
spaces-collapse = Contraer “{ $name }”
spaces-expand = Expandir “{ $name }”
spaces-strip = Espacios
spaces-strip-item =
    { $mark ->
        [busy] { $name }, trabajando
        [attention] { $name }, requiere atención
        [unread] { $name }, notificaciones sin leer
       *[none] { $name }
    }
spaces-edit-menu = Editar espacio…
spaces-delete-menu = Eliminar espacio…
spaces-run-recipe = Ejecutar receta

spaces-new-title = Nuevo espacio
spaces-create = Crear
spaces-edit-title = Editar espacio
spaces-save = Guardar
spaces-cancel = Cancelar
spaces-editor-description = Los espacios del mismo perfil comparten inicios de sesión (cookies), historial y marcadores.
spaces-editor-name = Nombre:
spaces-editor-name-placeholder = Trabajo
spaces-editor-key = Clave:
spaces-editor-key-note =
    Minúsculas, números, - y _.
    Se usa para la carpeta de trabajo (~/.noctis/…) y, junto con la clave del perfil, para NOCTIS_CONNECT_SPACE (perfil/espacio) de los agentes externos.
spaces-editor-key-taken = Otro espacio ya usa esta clave.
spaces-editor-key-folder-exists = Ya existe una carpeta de trabajo con esta clave.
spaces-editor-icon = Icono:
spaces-editor-color = Color:

spaces-delete-last = No se puede eliminar el último espacio
spaces-delete-title = ¿Eliminar “{ $name }”?
spaces-delete-description = Se cerrarán las pestañas y las terminales en ejecución de este espacio, y se eliminarán sus conversaciones y recetas. También se eliminará el perfil “{ $profile }”, con sus cookies, datos de sitios, historial y marcadores. La carpeta de trabajo se conserva. Esta acción no se puede deshacer.
spaces-delete-description-keep-data = Se cerrarán las pestañas y las terminales en ejecución de este espacio, y se eliminarán sus conversaciones y recetas. Las cookies, los datos de sitios, el historial y los marcadores se conservan, porque otros espacios los comparten. La carpeta de trabajo se conserva. Esta acción no se puede deshacer.
spaces-delete = Eliminar

spaces-icon-person = Persona
spaces-icon-briefcase = Maletín
spaces-icon-house = Casa
spaces-icon-book = Libro
spaces-icon-graduationcap = Estudios
spaces-icon-hammer = Martillo
spaces-icon-paintbrush = Pincel
spaces-icon-flask = Matraz
spaces-icon-cart = Carrito
spaces-icon-airplane = Avión
spaces-icon-gamecontroller = Juegos
spaces-icon-music-note = Música
spaces-icon-heart = Corazón
spaces-icon-star = Estrella

spaces-color-blue = Azul
spaces-color-purple = Morado
spaces-color-pink = Rosa
spaces-color-red = Rojo
spaces-color-orange = Naranja
spaces-color-yellow = Amarillo
spaces-color-green = Verde
spaces-color-teal = Verde azulado
spaces-color-gray = Gris
spaces-show-working-folder = Mostrar carpeta de trabajo en el Finder
spaces-working-folder-failed = No se pudo crear la carpeta de trabajo
spaces-key-change-failed = No se pudo cambiar la clave
spaces-key-change-folder-exists = Ya existe un elemento en { $path }, así que no se renombró la carpeta de trabajo. La clave no se cambió.
spaces-key-change-move-failed = No se pudo renombrar la carpeta de trabajo, así que la clave no se cambió: { $error }
spaces-key-change-save-failed = No se pudo guardar el cambio, así que la carpeta de trabajo se dejó como estaba y la clave no se cambió: { $error }
spaces-key-change-restore-failed = No se pudo guardar el cambio ni devolver la carpeta de trabajo a su lugar. Ahora está en { $path }. ({ $error })
spaces-space-in-profile = { $space } ({ $profile })
spaces-profile-label = Perfil:
spaces-new-profile = Nuevo perfil
spaces-profile-name-label = Nombre del perfil:
spaces-profile-key-label = Clave del perfil:
spaces-profile-name-placeholder = Trabajo
spaces-profile-key-note =
    Minúsculas, números, - y _.
    Nombra la carpeta que reúne las carpetas de trabajo de sus espacios (~/.noctis/…) y es la primera parte de NOCTIS_CONNECT_SPACE.
spaces-profile-key-taken = Otro perfil ya usa esta clave.
spaces-profile-key-folder-exists = Ya existe una carpeta con esta clave en ~/.noctis.
spaces-profile-edit-title = Editar perfil
spaces-profile-editor-description = Espacios de este perfil: { $spaces }. Comparten inicios de sesión (cookies), historial y marcadores.
spaces-edit-profile-menu = Editar perfil…
spaces-delete-profile-menu = Eliminar perfil…
spaces-profile-delete-last = No se puede eliminar el último perfil
spaces-profile-delete-title = ¿Eliminar el perfil “{ $name }”?
spaces-profile-delete-description =
    { $count ->
        [one] Se eliminará el espacio { $spaces } con sus pestañas, conversaciones y recetas, y se cerrarán sus terminales en ejecución.
       *[other] Se eliminarán los espacios { $spaces } con sus pestañas, conversaciones y recetas, y se cerrarán sus terminales en ejecución.
    } También se eliminarán las cookies, los datos de sitios, el historial y los marcadores del perfil. Las carpetas de trabajo se conservan. Esta acción no se puede deshacer.
