terminal-close = Fechar Terminal
terminal-cancel = Cancelar

terminal-strip-add = Novo Terminal

terminal-paste-title = Colar este texto?
terminal-paste-warning = Ele pode ser executado como comando.
terminal-paste = Colar
terminal-paste-more =
    { $lines ->
        [0] …e mais { $chars } caracteres. Termina com:
        [one] …e mais { $chars } caracteres em mais 1 linha. Termina com:
       *[other] …e mais { $chars } caracteres em mais { $lines } linhas. Termina com:
    }
terminal-clipboard-read-title = Permitir que um programa do terminal leia a área de transferência?
terminal-clipboard-read-warning = Um programa do terminal está tentando ler a área de transferência. O que ele ler pode ser enviado a outro lugar, como a outro computador via SSH. A área de transferência contém:
terminal-clipboard-read-allow = Permitir
terminal-clipboard-read-deny = Não Permitir

terminal-command-failed = O comando falhou (código de saída { $code })
terminal-command-finished = Comando concluído
# Notification body: where the command ran, and how long it took.
terminal-notification-body = { $place } · { $elapsed }
terminal-of-space = Terminal do espaço “{ $name }”
terminal-elapsed-seconds = { $seconds } s
terminal-elapsed-minutes = { $minutes } min { $seconds } s
terminal-elapsed-hours = { $hours } h { $minutes } min
terminal-close-window = Fechar janela
terminal-quit = Encerrar
terminal-turn-off = Desativar
terminal-close-running-title-terminal = Fechar este terminal?
terminal-close-running-title-window = Fechar esta janela?
terminal-close-running-title-quit = Encerrar o Noctis?
terminal-turn-off-running-title = Desativar o terminal?
terminal-close-running-message =
    { $count ->
        [one] Um programa ainda está em execução em um terminal. Fechar vai encerrá-lo.
       *[other] Programas ainda estão em execução em { $count } terminais. Fechar vai encerrá-los.
    }
