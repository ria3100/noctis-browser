library-history = Histórico
library-bookmarks = Favoritos
library-history-in-space = Histórico ({ $space })
library-bookmarks-in-space = Favoritos ({ $space })
library-search-history = Buscar no Histórico
library-search-bookmarks = Buscar nos Favoritos
library-column-title = Título
library-column-url = URL
library-column-time = Data
library-column-name = Nome
library-open-in-new-tab = Abrir em Nova Aba
library-copy-url = Copiar URL
library-delete-from-history = Apagar do Histórico
library-rename-row = Renomear…
library-delete-from-bookmarks = Apagar dos Favoritos
library-cancel = Cancelar

library-rename-bookmark = Renomear Favorito
library-rename = Renomear

library-clear-history = Limpar Histórico…
library-clear-history-title = Limpar o histórico?
library-clear-history-message = Remove do histórico as páginas visitadas no período escolhido.
library-clear-last-hour = A Última Hora
library-clear-today = Hoje
library-clear-today-yesterday = Hoje e Ontem
library-clear-all = Todo o Histórico
library-clear = Limpar

library-downloads = Downloads
library-downloads-clear = Limpar
library-downloads-clear-tooltip = Remove da lista os downloads concluídos (os arquivos são mantidos)
# File name used when a download has no name of its own.
library-download-default-name = download
library-download-progress = { $completed } de { $total }
library-download-cancel = Parar
library-download-show-in-finder = Mostrar no Finder
library-download-failed = Falhou
library-download-cancelled = Interrompido

library-import-title = Importar de Outro Navegador
library-import-message = Adiciona favoritos e histórico ao espaço escolhido (URLs já existentes são ignorados e a estrutura de pastas não é mantida). Não é preciso encerrar o outro navegador.
library-import-confirm = Importar
library-import-field-browser = Navegador:
library-import-field-items = Importar:
library-import-field-space = Espaço:
library-import-none = Nenhum navegador disponível para importação
library-import-none-message = Não foram encontrados dados do Safari, de navegadores baseados no Chromium (Chrome, Arc, Brave, Edge, Vivaldi, Opera) nem de navegadores baseados no Firefox (Firefox, Zen).
library-import-browser-profile = { $browser } ({ $profile })
library-import-done = Importado de { $browser }
library-import-done-bookmarks =
    { $bookmarks ->
        [1] 1 novo favorito
       *[other] { $bookmarks } novos favoritos
    }
library-import-done-history =
    { $history ->
        [1] 1 item de histórico
       *[other] { $history } itens de histórico
    }
library-import-done-both =
    { $bookmarks ->
        [1] 1 novo favorito
       *[other] { $bookmarks } novos favoritos
    }, { $history ->
        [1] 1 item de histórico
       *[other] { $history } itens de histórico
    }
library-import-failed = Não foi possível importar
library-import-error-permission = O macOS não permitiu ler os dados de { $browser }. Permita o noctis em Ajustes do Sistema > Privacidade e Segurança > Acesso Total ao Disco e tente novamente.
library-import-error-not-found = Os dados de { $browser } não foram encontrados.
library-import-error-format = Não foi possível ler o formato dos dados de { $browser }.
library-import-error-read = Não foi possível ler os dados de { $browser } ({ $error }).
library-import-error-database = Não foi possível ler o banco de dados de { $browser } ({ $error }).
library-import-open-settings = Abrir Ajustes do Sistema
library-import-close = Fechar
