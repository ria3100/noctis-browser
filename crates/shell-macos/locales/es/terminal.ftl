terminal-close = Cerrar terminal
terminal-cancel = Cancelar

terminal-strip-add = Nuevo terminal

terminal-paste-title = ¿Pegar este texto?
terminal-paste-warning = Podría ejecutarse como un comando.
terminal-paste = Pegar

terminal-command-failed = El comando ha fallado (código de salida { $code })
terminal-command-finished = El comando ha terminado
# Notification body: where the command ran, and how long it took.
terminal-notification-body = { $place } · { $elapsed }
terminal-of-space = Terminal del espacio “{ $name }”
terminal-elapsed-seconds = { $seconds } s
terminal-elapsed-minutes = { $minutes } min { $seconds } s
terminal-elapsed-hours = { $hours } h { $minutes } min
terminal-close-window = Cerrar ventana
terminal-quit = Salir
terminal-turn-off = Desactivar
terminal-close-running-title-terminal = ¿Cerrar este terminal?
terminal-close-running-title-window = ¿Cerrar esta ventana?
terminal-close-running-title-quit = ¿Salir de Noctis?
terminal-turn-off-running-title = ¿Desactivar el terminal?
terminal-close-running-message =
    { $count ->
        [one] Todavía se está ejecutando un programa en un terminal. Al cerrar, se detendrá.
       *[other] Todavía se están ejecutando programas en { $count } terminales. Al cerrar, se detendrán.
    }
