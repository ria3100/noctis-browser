recipes-heading = Receitas
recipes-add = Adicionar uma receita
recipes-add-description = Salva um pedido, um espaço e um agente para executá-los de novo a qualquer momento. As receitas também podem ser executadas em um horário definido (somente com o noctis aberto). Você também pode criar uma com “Criar Receita a partir da Conversa…” no menu “…” da coluna do agente.
recipes-add-button = Adicionar…
recipes-run = Executar
recipes-run-ask = Executar…
recipes-edit = Editar…
recipes-delete = Apagar
recipes-delete-ask = Apagar…
recipes-delete-title = Apagar “{ $name }”?
recipes-delete-message = As execuções agendadas desta receita também param.
recipes-space-removed = (Espaço apagado)
recipes-summary = { $space } · { $agent }
recipes-summary-scheduled = { $space } · { $agent } · { $schedule }

recipes-schedule-never = Nunca
recipes-schedule-daily = Diariamente
recipes-schedule-weekly = Semanalmente
recipes-schedule-every =
    { $hours ->
        [1] A cada hora
       *[other] A cada { $hours } horas
    }
recipes-schedule-daily-at = Diariamente às { $time }
recipes-schedule-weekly-at = Semanalmente, { $weekday } às { $time }
recipes-hour = { $hour } h
recipes-minute = { $minute } min

recipes-add-title = Adicionar Receita
recipes-add-confirm = Adicionar
recipes-edit-title = Editar Receita
recipes-save = Salvar
recipes-from-conversation-title = Salvar Conversa como Receita
recipes-cancel = Cancelar
# {{name}} and {{name=default}} are syntax the user types; keep them as is.
recipes-editor-message = Escreva {"{{"}nome{"}}"} ou {"{{"}nome=padrão{"}}"} no pedido para que um valor seja solicitado ao executar a receita (execuções agendadas usam o padrão). O dia da semana e o horário são usados quando a repetição é Diariamente ou Semanalmente.
recipes-name-placeholder = Resumo das notícias da manhã
recipes-prompt-placeholder = Encontre 5 notícias de hoje sobre {"{{"}tema=Rust{"}}"} e resuma os pontos principais.
recipes-field-name = Nome:
recipes-field-prompt = Pedido:
recipes-field-space = Espaço:
recipes-field-agent = Agente:
recipes-field-schedule = Repetir:
recipes-field-weekday = Dia da semana:
recipes-field-time = Horário:

recipes-variables-title = Executar Receita “{ $name }”
recipes-variables-message = Digite os valores a inserir no pedido.
recipes-variable-label = { $name }:

recipes-notification-title = Receita “{ $name }”
recipes-notification-approval = Aguardando sua aprovação de uma ação. Clique para abrir a conversa.
recipes-notification-unconfirmed = Interrompido porque a ação não foi confirmada em uma hora. Clique para abrir a conversa.
recipes-notification-finished = A receita “{ $name }” foi concluída
recipes-notification-open = Clique para abrir a conversa.

recipes-menu-none = Nenhuma Receita
recipes-menu-manage = Gerenciar Receitas…
recipes-run-failed = Não é possível executar a receita
recipes-run-failed-message = O espaço da receita não foi encontrado ou não foi possível iniciar o agente.
