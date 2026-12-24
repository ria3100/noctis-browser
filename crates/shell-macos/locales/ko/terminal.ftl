terminal-close = 터미널 닫기
terminal-cancel = 취소

terminal-strip-add = 새로운 터미널

terminal-paste-title = 이 텍스트를 붙여넣겠습니까?
terminal-paste-warning = 명령어로 실행될 수 있습니다.
terminal-paste = 붙여넣기
terminal-paste-more =
    { $lines ->
        [0] …그 외 { $chars }자가 더 있습니다. 끝부분:
        [one] …그 외 { $chars }자(1줄)가 더 있습니다. 끝부분:
       *[other] …그 외 { $chars }자({ $lines }줄)가 더 있습니다. 끝부분:
    }
terminal-clipboard-read-title = 터미널의 프로그램이 클립보드를 읽도록 허용하겠습니까?
terminal-clipboard-read-warning = 터미널의 프로그램이 클립보드를 읽으려고 합니다. 읽은 내용은 SSH로 연결된 다른 컴퓨터 등 다른 곳으로 전송될 수 있습니다. 클립보드 내용:
terminal-clipboard-read-allow = 허용
terminal-clipboard-read-deny = 허용 안 함

terminal-command-failed = 명령어 실패(종료 코드 { $code })
terminal-command-finished = 명령어 완료
# Notification body: where the command ran, and how long it took.
terminal-notification-body = { $place } · { $elapsed }
terminal-of-space = ‘{ $name }’ 스페이스의 터미널
terminal-elapsed-seconds = { $seconds }초
terminal-elapsed-minutes = { $minutes }분 { $seconds }초
terminal-elapsed-hours = { $hours }시간 { $minutes }분
terminal-close-window = 윈도우 닫기
terminal-quit = 종료
terminal-turn-off = 끄기
terminal-close-running-title-terminal = 이 터미널을 닫겠습니까?
terminal-close-running-title-window = 이 윈도우를 닫겠습니까?
terminal-close-running-title-quit = Noctis를 종료하겠습니까?
terminal-turn-off-running-title = 터미널을 끄겠습니까?
terminal-close-running-message =
    { $count ->
        [1] 터미널에서 프로그램이 실행 중입니다. 닫으면 종료됩니다.
       *[other] { $count }개의 터미널에서 프로그램이 실행 중입니다. 닫으면 종료됩니다.
    }
