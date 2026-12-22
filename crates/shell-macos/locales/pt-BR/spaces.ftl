spaces-personal = Pessoal
spaces-main = Principal

spaces-new-tab = Nova Aba
spaces-new-space = Novo Espaço…
spaces-new-tab-in-space = Abrir uma nova aba neste espaço
spaces-new-tab-in-named-space = Abrir uma nova aba em “{ $name }”
# VoiceOver label of a space heading; pressing it makes the space current.
spaces-header-accessibility = { $name }, espaço
spaces-collapse = Recolher “{ $name }”
spaces-expand = Expandir “{ $name }”
spaces-strip = Espaços
spaces-strip-item =
    { $mark ->
        [busy] { $name }, trabalhando
        [attention] { $name }, requer atenção
        [unread] { $name }, notificações não lidas
       *[none] { $name }
    }
spaces-edit-menu = Editar Espaço…
spaces-delete-menu = Apagar Espaço…
spaces-run-recipe = Executar Receita

spaces-new-title = Novo Espaço
spaces-create = Criar
spaces-edit-title = Editar Espaço
spaces-save = Salvar
spaces-cancel = Cancelar
spaces-editor-description = Espaços do mesmo perfil compartilham logins (cookies), histórico e favoritos.
spaces-editor-name = Nome:
spaces-editor-name-placeholder = Trabalho
spaces-editor-key = Chave:
spaces-editor-key-note =
    Letras minúsculas, números, - e _.
    Usada na pasta de trabalho (~/.noctis/…) e, com a chave do perfil, em NOCTIS_CONNECT_SPACE (perfil/espaço) dos agentes externos.
spaces-editor-key-taken = Outro espaço já usa esta chave.
spaces-editor-key-folder-exists = Já existe uma pasta de trabalho com esta chave.
spaces-editor-icon = Ícone:
spaces-editor-color = Cor:

spaces-delete-last = O último espaço não pode ser apagado
spaces-delete-title = Apagar “{ $name }”?
spaces-delete-description = As abas deste espaço serão fechadas, seus terminais em execução encerrados e suas conversas e receitas apagadas. O perfil “{ $profile }” também será apagado, com seus cookies, dados de sites, histórico e favoritos. A pasta de trabalho é mantida. Esta ação não pode ser desfeita.
spaces-delete-description-keep-data = As abas deste espaço serão fechadas, seus terminais em execução encerrados e suas conversas e receitas apagadas. Cookies, dados de sites, histórico e favoritos são mantidos, pois outros espaços os compartilham. A pasta de trabalho é mantida. Esta ação não pode ser desfeita.
spaces-delete = Apagar

spaces-icon-person = Pessoa
spaces-icon-briefcase = Pasta Executiva
spaces-icon-house = Casa
spaces-icon-book = Livro
spaces-icon-graduationcap = Escola
spaces-icon-hammer = Martelo
spaces-icon-paintbrush = Pincel
spaces-icon-flask = Frasco
spaces-icon-cart = Carrinho
spaces-icon-airplane = Avião
spaces-icon-gamecontroller = Jogo
spaces-icon-music-note = Música
spaces-icon-heart = Coração
spaces-icon-star = Estrela

spaces-color-blue = Azul
spaces-color-purple = Roxo
spaces-color-pink = Rosa
spaces-color-red = Vermelho
spaces-color-orange = Laranja
spaces-color-yellow = Amarelo
spaces-color-green = Verde
spaces-color-teal = Verde-azulado
spaces-color-gray = Cinza
spaces-show-working-folder = Mostrar Pasta de Trabalho no Finder
spaces-working-folder-failed = Não foi possível criar a pasta de trabalho
spaces-key-change-failed = Não foi possível alterar a chave
spaces-key-change-folder-exists = Já existe um item em { $path }, então a pasta de trabalho não foi renomeada. A chave não foi alterada.
spaces-key-change-move-failed = Não foi possível renomear a pasta de trabalho, então a chave não foi alterada: { $error }
spaces-key-change-save-failed = Não foi possível salvar a alteração, então a pasta de trabalho voltou ao lugar e a chave não foi alterada: { $error }
spaces-key-change-restore-failed = Não foi possível salvar a alteração nem devolver a pasta de trabalho ao lugar. Ela agora está em { $path }. ({ $error })
spaces-space-in-profile = { $space } ({ $profile })
spaces-profile-label = Perfil:
spaces-new-profile = Novo Perfil
spaces-profile-name-label = Nome do Perfil:
spaces-profile-key-label = Chave do Perfil:
spaces-profile-name-placeholder = Trabalho
spaces-profile-key-note =
    Letras minúsculas, números, - e _.
    Dá nome à pasta que reúne as pastas de trabalho dos seus espaços (~/.noctis/…) e é a primeira parte de NOCTIS_CONNECT_SPACE.
spaces-profile-key-taken = Outro perfil já usa esta chave.
spaces-profile-key-folder-exists = Já existe uma pasta com esta chave em ~/.noctis.
spaces-profile-edit-title = Editar Perfil
spaces-profile-editor-description = Espaços deste perfil: { $spaces }. Eles compartilham logins (cookies), histórico e favoritos.
spaces-edit-profile-menu = Editar Perfil…
spaces-delete-profile-menu = Apagar Perfil…
spaces-profile-delete-last = O último perfil não pode ser apagado
spaces-profile-delete-title = Apagar o perfil “{ $name }”?
spaces-profile-delete-description =
    { $count ->
        [one] O espaço { $spaces } será apagado com suas abas, conversas e receitas, e seus terminais em execução serão encerrados.
       *[other] Os espaços { $spaces } serão apagados com suas abas, conversas e receitas, e seus terminais em execução serão encerrados.
    } Cookies, dados de sites, histórico e favoritos do perfil também serão apagados. As pastas de trabalho são mantidas. Esta ação não pode ser desfeita.
