terminal-close = Terminal schließen
terminal-cancel = Abbrechen

terminal-strip-add = Neues Terminal

terminal-paste-title = Diesen Text einsetzen?
terminal-paste-warning = Er könnte als Befehl ausgeführt werden.
terminal-paste = Einsetzen
terminal-paste-more =
    { $lines ->
        [0] … und { $chars } weitere Zeichen. Der Text endet mit:
        [one] … und { $chars } weitere Zeichen in 1 weiteren Zeile. Der Text endet mit:
       *[other] … und { $chars } weitere Zeichen in { $lines } weiteren Zeilen. Der Text endet mit:
    }
terminal-clipboard-read-title = Einem Programm im Terminal das Lesen der Zwischenablage erlauben?
terminal-clipboard-read-warning = Ein Programm im Terminal versucht, die Zwischenablage zu lesen. Was es liest, kann weitergegeben werden, etwa über SSH an einen anderen Computer. Die Zwischenablage enthält:
terminal-clipboard-read-allow = Erlauben
terminal-clipboard-read-deny = Nicht erlauben

terminal-command-failed = Befehl fehlgeschlagen (Exit-Code { $code })
terminal-command-finished = Befehl abgeschlossen
# Notification body: where the command ran, and how long it took.
terminal-notification-body = { $place } · { $elapsed }
terminal-of-space = Terminal des Space „{ $name }“
terminal-elapsed-seconds = { $seconds } s
terminal-elapsed-minutes = { $minutes } min { $seconds } s
terminal-elapsed-hours = { $hours } h { $minutes } min
terminal-close-window = Fenster schließen
terminal-quit = Beenden
terminal-turn-off = Deaktivieren
terminal-close-running-title-terminal = Dieses Terminal schließen?
terminal-close-running-title-window = Dieses Fenster schließen?
terminal-close-running-title-quit = Noctis beenden?
terminal-turn-off-running-title = Terminal deaktivieren?
terminal-close-running-message =
    { $count ->
        [one] In einem Terminal läuft noch ein Programm. Beim Schließen wird es beendet.
       *[other] In { $count } Terminals laufen noch Programme. Beim Schließen werden sie beendet.
    }
