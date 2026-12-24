terminal-close = 關閉終端機
terminal-cancel = 取消

terminal-strip-add = 新增終端機

terminal-paste-title = 要貼上此文字嗎？
terminal-paste-warning = 它可能會被當作指令執行。
terminal-paste = 貼上
terminal-paste-more =
    { $lines ->
        [0] ⋯⋯另有 { $chars } 個字元。結尾為：
        [one] ⋯⋯另有 { $chars } 個字元（1 行）。結尾為：
       *[other] ⋯⋯另有 { $chars } 個字元（{ $lines } 行）。結尾為：
    }
terminal-clipboard-read-title = 要允許終端機中的程式讀取剪貼板嗎？
terminal-clipboard-read-warning = 終端機中的程式正在嘗試讀取剪貼板。讀取的內容可能會被傳送到其他地方，例如透過 SSH 連線的另一台電腦。剪貼板的內容：
terminal-clipboard-read-allow = 允許
terminal-clipboard-read-deny = 不允許

terminal-command-failed = 指令失敗（結束代碼 { $code }）
terminal-command-finished = 指令已完成
# Notification body: where the command ran, and how long it took.
terminal-notification-body = { $place } · { $elapsed }
terminal-of-space = 空間「{ $name }」的終端機
terminal-elapsed-seconds = { $seconds } 秒
terminal-elapsed-minutes = { $minutes } 分 { $seconds } 秒
terminal-elapsed-hours = { $hours } 小時 { $minutes } 分
terminal-close-window = 關閉視窗
terminal-quit = 結束
terminal-turn-off = 關閉
terminal-close-running-title-terminal = 要關閉此終端機嗎？
terminal-close-running-title-window = 要關閉此視窗嗎？
terminal-close-running-title-quit = 要結束 Noctis 嗎？
terminal-turn-off-running-title = 要關閉終端機嗎？
terminal-close-running-message =
    { $count ->
        [1] 終端機中仍有程式在執行。關閉會將其終止。
       *[other] { $count } 個終端機中仍有程式在執行。關閉會將其終止。
    }
