window-toolbar-address = Endereço
window-toolbar-navigation = Mostrar ou Ocultar Abas, Voltar, Avançar, Recarregar
window-toggle-tabs = Mostrar ou ocultar abas
window-back = Voltar
window-forward = Avançar
window-reload = Recarregar
window-stop-loading = Parar de carregar
window-agent = Agente
window-agent-open = Abrir o agente
window-agent-close = Fechar o agente

window-new-tab = Nova Aba
window-new-tab-label = Nova Aba
window-new-window = Nova Janela
window-history = Histórico
window-bookmarks = Favoritos
window-downloads = Downloads
window-settings = Ajustes…
window-responsive-design-mode = Modo de Design Responsivo
window-show-web-inspector = Mostrar Inspetor da Web
window-terminal = Terminal
window-more = Mais
window-zoom = Zoom
window-zoom-out = Reduzir
window-zoom-in = Ampliar
window-full-screen = Tela cheia

window-address-placeholder = Busque ou digite o nome do site
window-address-placeholder-private = Navegação Privada — Busque ou digite o nome do site
window-fill-password-help = Preencher uma senha
window-fill-password-title = Preencher a senha de { $host }
window-fill-password-message = Clique no campo do nome de usuário com a tecla Control pressionada e escolha Preenchimento Automático › Senhas… para preencher uma senha salva no app Senhas.
window-fill-password = Preencher
window-fill-password-no-field = Esta página não tem nenhum campo de senha para preencher.
window-reader-mode = Modo leitor
window-translate = Traduzir
window-ad-blocking = Bloqueio de anúncios
window-add-bookmark = Adicionar favorito
window-secure-connection = Conexão segura
window-translate-page = Traduzir página
window-translating = Traduzindo (clique para mostrar o original)
window-show-original = Mostrar original
window-blocker-off = Sem bloqueio em { $domain } (clique para bloquear)
window-blocker-on = Bloqueando anúncios e rastreadores em { $domain } (clique para parar)
window-popups-blocked = Pop-ups bloqueados nesta página
window-popups-open = Abrir { $url }
window-popups-always-allow = Sempre Permitir Pop-ups em { $site }

# Inserted as { $what } into the site permission prompt, e.g. "example.com wants to use your camera".
window-permission-camera = a câmera
window-permission-microphone = o microfone
window-permission-camera-and-microphone = a câmera e o microfone
window-permission-location = sua localização

# File name for a PDF export of a page without a title.
window-pdf-default-name = Página

window-open-link-in-new-tab = Abrir Link em Nova Aba
window-open-link-in-private-window = Abrir Link em Janela Privada
window-open-image-in-new-tab = Abrir Imagem em Nova Aba

window-find-placeholder = Buscar na página
window-find-previous = Buscar anterior (⇧⌘G)
window-find-next = Buscar seguinte (⌘G)
window-find-close = Fechar (Esc)

window-search = Buscar
window-palette-placeholder = Buscar abas, comandos, favoritos e histórico
window-palette-open-hint = ↩ Nova Aba   ⇧↩ Esta Aba   ⌥↩ Split View   ⌘↩ Pré-visualização
window-palette-private = Privada
window-palette-tab = Aba · { $space }
window-palette-search = Buscar “{ $query }” no { $engine }
window-palette-open = Abrir { $url }
window-palette-ask =
    { $known ->
        [yes] Perguntar a { $agent } sobre esta página: { $query }
       *[no] Perguntar ao agente sobre esta página: { $query }
    }
window-palette-terminal = Executar “{ $command }” em um novo terminal

window-new-tab-page-placeholder = Busque com { $engine } ou digite um URL
window-new-tab-page-add-shortcut = Adicionar Atalho
window-new-tab-page-edit-shortcut = Editar Atalho
window-new-tab-page-edit-shortcut-menu = Editar Atalho…
window-new-tab-page-delete = Apagar
window-new-tab-page-done = OK
window-new-tab-page-cancel = Cancelar
window-new-tab-page-name = Nome

window-ai-summarize-page =
    { $known ->
        [yes] Resumir Esta Página com { $agent }
       *[no] Resumir Esta Página com o Agente
    }
window-ai-ask-about-page =
    { $known ->
        [yes] Perguntar a { $agent } sobre Esta Página
       *[no] Perguntar ao Agente sobre Esta Página
    }
window-ai-explain-selection-inline = Explicar Seleção Aqui
window-ai-explain-selection =
    { $known ->
        [yes] Pedir a { $agent } para Explicar a Seleção
       *[no] Pedir ao Agente para Explicar a Seleção
    }
# Sent to the agent as the user's message, followed by the quoted selection.
window-ai-explain-selection-prompt = Explique a seguinte parte desta página.

window-peek-open-in-tab = Abrir em Aba
window-peek-close = Fechar pré-visualização
window-peek-close-tooltip = Fechar pré-visualização (Esc)
window-peek-link = Pré-visualizar Link

# Device name in the responsive design mode menu, e.g. "iPad Air 11-inch".
window-responsive-device-size = { $model } de { $inches } polegadas
window-responsive-rotate = Girar
window-responsive-scale = Escala da tela (devicePixelRatio)
window-responsive-iphone-user-agent = Agente de usuário de iPhone
window-responsive-done = OK
window-responsive-custom = Personalizado

window-theme-system = Igual ao Sistema
window-theme-light = Claro
window-theme-dark = Escuro
window-translation-engine-system = Tradução do macOS (no Dispositivo)
window-translation-engine-claude = Claude Code
window-translation-engine-agy = Antigravity

window-split-divider = Largura da Split View
window-split-view = Split View
window-split-stop = Sair da Split View
window-split-with-current = Split View com a Aba Atual
window-tab-reload = Recarregar
window-tab-duplicate = Duplicar Aba
window-tab-copy-url = Copiar URL
window-tab-add-bookmark = Adicionar Favorito
window-tab-remove-bookmark = Remover Favorito
window-sleep-tab = Suspender Aba
window-close-tab = Fechar Aba
window-agent-approval-title = Confirmação do agente
window-agent-approval-site = { $agent } quer “{ $action }” em { $site }
window-agent-approval-risk = { $agent } quer fazer isto: { $reason }
window-find-case-sensitive = Diferenciar maiúsculas e minúsculas
window-copied-page-url = URL da página copiada
window-copied-markdown-link = Link Markdown copiado
screenshot-select-hint = Arraste para selecionar uma área. Pressione Esc para cancelar.
screenshot-saved = Captura copiada e salva em { $folder }
screenshot-copied = Captura copiada
screenshot-failed = Não foi possível fazer a captura
# File name of a screenshot; date and time come as 2026-12-19 and 16.40.12.
screenshot-file-name = Captura de Tela { $date } às { $time }
