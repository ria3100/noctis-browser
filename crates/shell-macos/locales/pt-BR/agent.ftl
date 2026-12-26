agent-external = Agente Externo
agent-cancel = Cancelar
agent-list-separator = {", "}
agent-not-found = { $agent } ({ $program }) não foi encontrado. Instale-o e inicie a sessão, depois envie novamente.
agent-summarize-prompt = Resuma esta página.

agent-chat-picker = Agente
agent-chat-new = Novo Agente
agent-chat-more = Mais
agent-chat-hidden-tabs = Abas ocultas
agent-chat-hidden-tabs-header = { $count ->
        [one] 1 aba oculta
       *[other] { $count } abas ocultas
    }
agent-chat-show-hidden-tab = Mostrar na barra lateral
agent-chat-width = Largura do agente
agent-chat-message = Mensagem
agent-chat-message-placeholder = Mensagem
agent-chat-external-placeholder = Dê instruções pelo agente externo
agent-chat-send = Enviar
agent-chat-send-tooltip = Enviar (Enter)
agent-chat-stop = Parar
agent-chat-attach = Anexar Aba
agent-chat-attach-none = Nenhuma Aba para Anexar
agent-chat-detach = Remover Anexo
agent-chat-detach-tooltip = { $title } (clique para remover)
agent-chat-compare-header = Aba para Comparar com a Aba Atual
agent-chat-compare-none = Nenhuma Aba para Comparar
agent-chat-external-session = Conexão de Agente Externo
agent-chat-connect-external = Conectar de um Agente Externo…
agent-chat-subtitle-model = { $agent } · { $model }
agent-chat-copy-command = Copiar Comando de Conexão (Claude Code)
agent-chat-copy-config = Copiar Ajustes de Conexão (MCP JSON)
agent-chat-model = Modelo
agent-chat-effort = Esforço de Raciocínio
agent-chat-effort-low = Baixo
agent-chat-effort-medium = Médio
agent-chat-effort-high = Alto
agent-chat-default-choice = Padrão
agent-chat-delegate = Deixar o Haiku Operar o Navegador
agent-chat-delegate-tooltip = A conversa continua no modelo escolhido; as ações na página são entregues a um subagente Haiku
agent-chat-save-recipe = Criar Receita a partir da Conversa…
agent-chat-auto-approve = Não Confirmar Ações na Página
agent-chat-clear = Limpar Conversa (/clear)
agent-chat-delete = Apagar Agente
agent-chat-external-intro =
    Permite que um agente executado fora do Noctis (como a CLI do Claude Code) leia e opere as abas de “{ $space }”. Os outros espaços não são afetados.

    Copie o comando ou os ajustes de conexão em “…” no canto superior direito e execute-o no Terminal ou cole-os nos ajustes do seu cliente MCP. O agente só pode se conectar enquanto o Noctis estiver aberto. As confirmações e o registro das ações aparecem neste agente. Para encerrar a conexão, apague este agente.
agent-chat-intro = { $agent } pode ler e operar as abas de “{ $space }”. Os outros espaços não são afetados.
agent-chat-start = Envie uma mensagem para iniciar um agente Claude Code neste espaço. Você também pode escolher um agente com o botão no canto superior direito.
agent-chat-typing = Aguardando resposta
agent-chat-prompt-settings = Editar comandos rápidos

agent-notice-denied = O Noctis recusou { $tool } (ações fora do navegador não são permitidas)
agent-notice-interrupted = O agente foi interrompido porque você usou uma aba que ele estava operando. Envie uma mensagem para continuar.

agent-approval-once = { $agent } quer fazer o seguinte. Verifique antes de permitir.
agent-approval-reason-label = Motivo
agent-approval-site = { $agent } quer usar “{ $action }” neste site
# Subject of the confirmations above when the agent's name is unknown.
agent-name-unknown = O agente
agent-approval-allow-once = Permitir uma Vez
agent-approval-allow-site = Permitir neste Site
agent-approval-read-in-column = Ler na coluna do agente
agent-approval-allowed-once = Permitido (somente desta vez)
agent-approval-allowed-site = Permitido (você pode revogar em Permissões de Sites)
agent-approval-deny = Não Permitir
agent-approval-denied = Não permitido
agent-approval-show-tab = Mostrar aba

agent-risk-password-input = Digitar em um campo de senha
agent-risk-card-input = Inserir dados de cartão
agent-risk-password-form = Enviar um formulário com senha
agent-risk-card-form = Enviar um formulário com dados de cartão
agent-risk-form = Enviar o formulário “{ $label }” (pode ser irreversível, como uma compra ou exclusão)
agent-risk-button = Pressionar “{ $label }” (pode ser irreversível, como uma compra ou exclusão)
agent-risk-frame = Clicar ou pressionar Return dentro de um quadro incorporado cujo conteúdo não pôde ser verificado
agent-risk-fetch = Enviar uma solicitação { $method } com cookies ({ $url })
agent-risk-fetch-body = { $length ->
        [one] Conteúdo (1 caractere):
       *[other] Conteúdo ({ $length } caracteres):
    }
agent-risk-fetch-headers = { $count ->
        [one] Cabeçalho adicionado pelo agente:
       *[other] Cabeçalhos adicionados pelo agente ({ $count }):
    }
agent-risk-fetch-redirect = Seguir um redirecionamento desta solicitação, cujo destino não é conhecido de antemão
agent-risk-upload = Passar arquivos da pasta de trabalho para a página ({ $files })
agent-risk-recipient = Destinatário: { $origin }
agent-risk-in-frame = Dentro de um quadro de { $frame } incorporado em { $page }
agent-risk-devtools = Executar o comando { $method } do Inspetor da Web (pode ler e gravar cookies e dados armazenados, executar scripts ou interceptar solicitações)
agent-risk-devtools-params = { $length ->
        [one] Parâmetros (1 caractere):
       *[other] Parâmetros ({ $length } caracteres):
    }
agent-risk-script = Executar um script que pode ler cookies e dados armazenados, comunicar-se com outros sites, ou clicar em botões e enviar formulários
agent-risk-script-first = Executar um script em { $site } (se você permitir, esta conversa poderá continuar executando scripts neste site sem perguntar, exceto os que são sempre confirmados)
agent-risk-dialog-confirm = Responder OK à pergunta da página “{ $message }”
agent-risk-dialog-prompt = Digitar “{ $text }” na solicitação da página “{ $message }” e responder OK
agent-risk-script-code = { $length ->
        [one] Script (1 caractere):
       *[other] Script ({ $length } caracteres):
    }
agent-risk-network-mock = Alterar as solicitações ou respostas de URLs que correspondem a { $url } (vale para todos os sites visitados na aba)
agent-risk-mock-only-method = Somente solicitações { $method }
agent-risk-mock-only-body = Somente solicitações cujo corpo corresponde a { $pattern }
agent-risk-mock-response-stage = Depois que o servidor responder, substituindo a resposta real
agent-risk-mock-fail = Fazê-las falhar com um erro de rede ({ $error })
agent-risk-mock-status = Responder com o status { $status }
agent-risk-mock-content-type = Tipo de conteúdo: { $kind }
agent-risk-mock-response-headers = Cabeçalhos da resposta:
agent-risk-mock-response-body = Corpo da resposta (a página o recebe como se o site o tivesse enviado):
agent-risk-mock-file = Responder com o conteúdo de { $path } da pasta de trabalho, que a página recebe
agent-risk-mock-redirect = Enviá-las para { $url } em vez disso
agent-risk-mock-method = Mudar o método para { $method }
agent-risk-mock-headers = Definir estes cabeçalhos de solicitação:
agent-risk-mock-body = Substituir o corpo da solicitação por:
agent-risk-extra-headers = Adicionar estes cabeçalhos a todas as solicitações em todos os sites visitados na aba, até serem removidos:
agent-upload-screenshot = a última captura de tela, de “{ $title }” ({ $url })
agent-risk-upload-screenshot = Passar { $source } para a página como { $name }
agent-risk-init-script = Executar este script antes dos scripts da página em todas as páginas e todos os sites que a aba abrir a partir de agora, até que seja removido
agent-risk-text-replace = Substituir texto nesta página e em todas as páginas que a aba abrir a partir de agora, até que seja interrompido:
agent-risk-text-replace-pair = “{ $from }” → “{ $to }”
agent-risk-file-page = Agir em um arquivo deste Mac ({ $url }), ao qual as permissões de sites não se aplicam
agent-risk-file-read = Ler um arquivo deste Mac ({ $url }), ao qual as permissões de sites não se aplicam
agent-risk-file-frames =
    { $count ->
        [one] Também inclui um arquivo mostrado em um quadro desta página:
       *[other] Também inclui { $count } arquivos mostrados em quadros desta página:
    }
agent-risk-frames-unchecked = Não foi possível verificar todos os quadros desta página, então ela pode mostrar outros arquivos também
agent-risk-unknown-page = Agir em uma página sem site ({ $url }), à qual as permissões de sites não se aplicam
agent-risk-cookies-read = Ler os cookies de { $site } (incluindo os de login)
agent-risk-cookies-change = Alterar os cookies de { $site }
agent-risk-heap-snapshot = Salvar um instantâneo da memória da página na pasta de trabalho (pode conter dados da página)

agent-tool-list-tabs = Listar abas
agent-tool-page-snapshot = Ler a estrutura da página
agent-tool-page-text = Ler o texto da página
agent-tool-page-selection = Ler o texto selecionado
agent-tool-page-screenshot = Fazer captura de tela
agent-tool-search-history = Buscar no histórico
agent-tool-list-bookmarks = Ver favoritos
agent-tool-click = Clicar
agent-tool-type = Digitar
agent-tool-press-key = Pressionar tecla
agent-tool-select-option = Selecionar
agent-tool-scroll = Rolar
agent-tool-wait-for = Aguardar
agent-tool-navigate = Abrir página
agent-tool-back = Voltar
agent-tool-forward = Avançar
agent-tool-reload = Recarregar
agent-tool-open-tab = Abrir aba
agent-tool-close-tab = Fechar aba
agent-tool-fetch = Enviar solicitação ao site
agent-tool-upload-file = Passar arquivo
agent-tool-batch = Executar várias ações
agent-tool-devtools-command = Comando do Inspetor da Web
agent-tool-network-mock = Simular solicitações de rede
agent-tool-har-export = Salvar tráfego de rede como HAR
agent-tool-emulate = Emular dispositivo
agent-tool-hover = Passar o ponteiro
agent-tool-drag = Arrastar
agent-tool-upload-image = Passar uma imagem
agent-tool-network-response = Ler detalhes da rede
agent-tool-devtools-events = Ler eventos do Inspetor da Web
agent-tool-performance = Medir o desempenho
agent-tool-cookies = Usar cookies
agent-tool-run = Executar um programa
agent-tool-flow-start = Começar a gravar um fluxo
agent-tool-flow-save = Salvar um fluxo
agent-tool-flow-list = Ver fluxos
agent-tool-flow-run = Executar um fluxo
agent-tool-gif-creator = Gravar um GIF
agent-tool-browser-config = Ver ajustes do navegador
agent-tool-delegate = Deixar o Haiku operar

agent-prompts = Comandos Rápidos
agent-prompts-row-description = { $text } ({ $target }, { $delivery })
agent-prompts-add = Adicionar comando
agent-prompts-add-description = Escolha um nome, o comando, as abas a passar e a forma de envio, e um botão será adicionado.
agent-prompts-add-button = Adicionar…
agent-prompts-move-up = Mover para Cima
agent-prompts-move-down = Mover para Baixo
agent-prompts-edit-button = Editar…
agent-prompts-delete = Apagar
agent-prompts-delete-ask = Apagar…
agent-prompts-delete-title = Apagar “{ $name }”?
agent-prompts-delete-message = O botão é removido da coluna do agente.
agent-prompts-add-title = Adicionar Comando
agent-prompts-add-confirm = Adicionar
agent-prompts-edit-title = Editar Comando
agent-prompts-save = Salvar
agent-prompts-editor-message = Ao clicar no botão, o comando é passado ao agente junto com as abas de destino.
agent-prompts-name-label = Nome:
agent-prompts-text-label = Comando:
agent-prompts-target-label = Abas:
agent-prompts-delivery-label = Ação:
agent-prompts-name-placeholder = Comparar abas
agent-prompts-text-placeholder = Compare as duas páginas anexadas e resuma as diferenças em uma tabela.

agent-prompt-target-page = Página Atual
agent-prompt-target-page-and-other = Página Atual e Mais Uma Aba
agent-prompt-target-space-tabs = Todas as Abas do Espaço
agent-prompt-target-none = Nenhuma
agent-prompt-delivery-send = Enviar Imediatamente
agent-prompt-delivery-insert = Colocar no Campo de Mensagem

# Default quick prompts, created in the UI language. The texts ask for the answer in this language.
agent-prompt-default-summarize-name = Resumir esta página
agent-prompt-default-summarize-text = Resuma os pontos principais desta página em 3 a 5 linhas, em português do Brasil, mesmo que a página esteja em outro idioma.
agent-prompt-default-explain-name = Explicar de forma simples
agent-prompt-default-explain-text = Explique em português do Brasil o conteúdo desta página de modo que alguém sem conhecimento prévio possa entender, esclarecendo os termos técnicos.
agent-prompt-default-compare-name = Comparar abas
agent-prompt-default-compare-text = Compare as duas páginas anexadas e resuma em uma tabela, em português do Brasil, o que elas têm em comum e em que diferem.

agent-clients = Agentes Externos
agent-clients-allow-connections = Permitir conexões de agentes
agent-clients-allow-connections-description = Quando desativado, agentes externos não podem se conectar: agentes no terminal, programas registrados abaixo e os que usam ajustes de conexão copiados. Agentes da coluna de agente não são afetados.
agent-clients-allow-connections-note = Quando desativado, agentes externos não podem se conectar. Agentes da coluna de agente não são afetados.
agent-clients-default-space = Espaço para Agentes Externos
agent-clients-default-space-description = Agentes externos se conectam a este espaço, a menos que o ambiente deles indique outro (veja abaixo). Enquanto nenhum for escolhido, a primeira conexão permite escolhê-lo ou criar um espaço para agentes. A permissão é solicitada uma vez por programa e por espaço.
agent-clients-connect-space = Espaço por Projeto
agent-clients-connect-space-description = Para conectar um projeto a outro espaço, indique-o no ambiente do agente.
agent-clients-create-on-connect = { $space } - Criado ao Conectar
agent-clients-registered = Registrado em { $file }.
agent-clients-registered-status = Registrado
agent-clients-unregister = Cancelar Registro
agent-clients-registered-elsewhere = Um Noctis de outro local está registrado em { $file }.
agent-clients-reregister = Registrar Novamente…
agent-clients-not-registered = Registra o Noctis em { $file }.
agent-clients-register = Registrar…
agent-clients-test-build = Indisponível em uma versão de teste, para que os ajustes dos seus agentes não mudem.
agent-clients-unknown-space = Espaço desconhecido
agent-clients-approved = { $name } ({ $space })
agent-clients-revoke = Revogar…
agent-clients-change-failed = Não foi possível alterar os ajustes de { $client }
agent-clients-registered-title = O Noctis foi registrado em { $client }
agent-clients-registered-message = Abra o { $client } novamente para usá-lo: sessões já abertas não carregam servidores MCP adicionados. Na primeira conexão, será perguntado se você permite a conexão e a qual espaço conectar.
agent-clients-revoke-title = Revogar a permissão de conexão de “{ $name }”?
agent-clients-revoke-message = Se estiver conectado, será desconectado. O registro da conversa é mantido. Você será consultado novamente na próxima conexão.
agent-clients-more = Mais
agent-clients-show-content = Mostrar Conteúdo Adicionado…
agent-clients-show-in-finder = Mostrar no Finder
agent-clients-confirm-title = Registrar o Noctis no { $client }?
agent-clients-confirm-command = O Noctis executa este comando:
agent-clients-confirm-file = Isto é adicionado a { $file }:
agent-clients-content-title = Adicionado ao { $client }
agent-clients-copy = Copiar
agent-clients-close = Fechar
agent-clients-manual-command = Execute este comando no Terminal e abra o { $client } novamente.
agent-clients-manual-file = Adicione isto manualmente a { $file } (por exemplo, dentro do objeto de configurações existente) e abra o { $client } novamente.

agent-client-connect-title = “{ $name }” quer se conectar ao Noctis
agent-client-connect-message =
    { $path }

    Se você permitir, ele poderá ler e operar as abas do espaço “{ $space }” (as confirmações de ações continuam aparecendo na coluna do agente).
agent-client-connect-choose-message =
    { $path }

    Se você permitir, ele poderá ler e operar as abas do espaço que você escolher (as confirmações de ações continuam aparecendo na coluna do agente).
agent-client-use-space = Usar “{ $space }”
agent-client-create-space = Criar um Espaço para Agentes ({ $space })
agent-client-create-space-note = Mantém os agentes separados das suas abas. Os logins são compartilhados com os outros espaços do mesmo perfil.
agent-client-space-failed-title = “{ $name }” não foi conectado
agent-client-space-failed-message = Não foi possível criar ou salvar o espaço da conexão. Conecte novamente para escolher outra vez.
agent-client-changed-message = O programa ou os espaços mudaram enquanto você escolhia. Conecte novamente para escolher outra vez.
agent-client-create-connect-message =
    { $path }

    Isso cria um espaço para agentes ({ $space }) em “{ $profile }” e se conecta a ele. Se você permitir, ele poderá ler e operar as abas desse espaço (as confirmações de ações continuam aparecendo na coluna do agente). Os logins são compartilhados com os outros espaços de “{ $profile }”.
agent-client-create-allow = Criar e Permitir
agent-client-allow = Permitir
agent-client-deny = Não Permitir
agent-client-bridge-missing = noctis-agent não foi encontrado
agent-client-claude-missing = O comando claude não foi encontrado (instale o Claude Code)
agent-client-home-missing = HOME não está definido
agent-client-unreadable = Não foi possível ler { $file } (o arquivo não foi alterado)

agent-translate-no-translation = A resposta não contém tradução
agent-translate-unreadable = Não foi possível ler a resposta
agent-translate-program-missing = { $program } não foi encontrado
agent-translate-launch-failed = Não foi possível abrir { $program }: { $error }
agent-translate-failed = { $program } falhou: { $error }

agent-assistant-device-not-eligible = A Apple Intelligence não está disponível neste Mac.
agent-assistant-not-enabled = A Apple Intelligence está desativada. Ative-a em Apple Intelligence e Siri, nos Ajustes do Sistema.
agent-assistant-not-ready = A Apple Intelligence está sendo preparada. Tente novamente mais tarde.
agent-assistant-unavailable = A Apple Intelligence não está disponível.

agent-explain-working = Explicando…
agent-explain-continue = Continuar com o Agente
agent-explain-unavailable =
    { $reason }
    Use “Continuar com o Agente” para pedir ao agente à direita que explique.
agent-explain-failed = Não foi possível explicar. { $error }
# Replaces list markers in the explanation; include a trailing space if the language uses one.
agent-explain-bullet = •{" "}
agent-explain-chat-prompt =
    Explique a seguinte parte desta página.

    { $quote }
