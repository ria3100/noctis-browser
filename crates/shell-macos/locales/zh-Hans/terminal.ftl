terminal-close = 关闭终端
terminal-cancel = 取消

terminal-strip-add = 新建终端

terminal-paste-title = 要粘贴此文本吗？
terminal-paste-warning = 它可能会作为命令运行。
terminal-paste = 粘贴
terminal-paste-more =
    { $lines ->
        [0] ……另有 { $chars } 个字符。结尾为：
        [one] ……另有 { $chars } 个字符（1 行）。结尾为：
       *[other] ……另有 { $chars } 个字符（{ $lines } 行）。结尾为：
    }
terminal-clipboard-read-title = 要允许终端中的程序读取剪贴板吗？
terminal-clipboard-read-warning = 终端中的程序正在尝试读取剪贴板。读取的内容可能会被发送到其他地方，例如通过 SSH 连接的另一台电脑。剪贴板的内容：
terminal-clipboard-read-allow = 允许
terminal-clipboard-read-deny = 不允许

terminal-command-failed = 命令失败（退出代码 { $code }）
terminal-command-finished = 命令已完成
# Notification body: where the command ran, and how long it took.
terminal-notification-body = { $place } · { $elapsed }
terminal-of-space = 空间“{ $name }”的终端
terminal-elapsed-seconds = { $seconds } 秒
terminal-elapsed-minutes = { $minutes } 分 { $seconds } 秒
terminal-elapsed-hours = { $hours } 小时 { $minutes } 分
terminal-close-window = 关闭窗口
terminal-quit = 退出
terminal-turn-off = 关闭
terminal-close-running-title-terminal = 要关闭此终端吗？
terminal-close-running-title-window = 要关闭此窗口吗？
terminal-close-running-title-quit = 要退出 Noctis 吗？
terminal-turn-off-running-title = 要关闭终端吗？
terminal-close-running-message =
    { $count ->
        [1] 终端中仍有程序在运行。关闭会将其终止。
       *[other] { $count } 个终端中仍有程序在运行。关闭会将其终止。
    }
