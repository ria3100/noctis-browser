terminal-close = ターミナルを閉じる
terminal-cancel = キャンセル

terminal-strip-add = 新規ターミナル

terminal-paste-title = この内容を貼り付けますか？
terminal-paste-warning = コマンドとして実行される可能性があります。
terminal-paste = 貼り付ける
terminal-paste-more =
    { $lines ->
        [0] …ほかに { $chars } 文字あります。末尾:
        [one] …ほかに { $chars } 文字（1 行）あります。末尾:
       *[other] …ほかに { $chars } 文字（{ $lines } 行）あります。末尾:
    }
terminal-clipboard-read-title = ターミナルのプログラムにクリップボードの読み取りを許可しますか？
terminal-clipboard-read-warning = ターミナルのプログラムがクリップボードを読み取ろうとしています。読み取った内容は、SSH 先のコンピュータなど、ほかの場所に送られる可能性があります。クリップボードの内容:
terminal-clipboard-read-allow = 許可
terminal-clipboard-read-deny = 許可しない

terminal-command-failed = コマンドが失敗しました（終了コード { $code }）
terminal-command-finished = コマンドが終わりました
terminal-notification-body = { $place }・{ $elapsed }
terminal-of-space = スペース「{ $name }」のターミナル
terminal-elapsed-seconds = { $seconds } 秒
terminal-elapsed-minutes = { $minutes } 分 { $seconds } 秒
terminal-elapsed-hours = { $hours } 時間 { $minutes } 分
terminal-close-window = ウィンドウを閉じる
terminal-quit = 終了
terminal-turn-off = オフにする
terminal-close-running-title-terminal = このターミナルを閉じますか？
terminal-close-running-title-window = このウィンドウを閉じますか？
terminal-close-running-title-quit = Noctis を終了しますか？
terminal-turn-off-running-title = ターミナルをオフにしますか？
terminal-close-running-message =
    { $count ->
        [1] ターミナルでプログラムが実行中です。閉じると終了します。
       *[other] { $count } 個のターミナルでプログラムが実行中です。閉じると終了します。
    }
