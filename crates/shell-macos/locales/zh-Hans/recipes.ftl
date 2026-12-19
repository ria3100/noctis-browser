recipes-heading = 配方
recipes-add = 添加配方
recipes-add-description = 存储请求、空间和智能体，以便随时再次运行。配方也可以在设定的时间运行（仅在 noctis 运行时）。也可以通过智能体栏“…”菜单中的“将对话制作为配方…”来创建。
recipes-add-button = 添加…
recipes-run = 运行
recipes-run-ask = 运行…
recipes-edit = 编辑…
recipes-delete = 删除
recipes-delete-ask = 删除…
recipes-delete-title = 要删除“{ $name }”吗？
recipes-delete-message = 此配方的定时运行也会停止。
recipes-space-removed = （已删除的空间）
recipes-summary = { $space } · { $agent }
recipes-summary-scheduled = { $space } · { $agent } · { $schedule }

recipes-schedule-never = 永不
recipes-schedule-daily = 每天
recipes-schedule-weekly = 每周
recipes-schedule-every = { $hours ->
        [1] 每小时
       *[other] 每 { $hours } 小时
    }
recipes-schedule-daily-at = 每天 { $time }
recipes-schedule-weekly-at = 每{ $weekday } { $time }
recipes-hour = { $hour } 时
recipes-minute = { $minute } 分

recipes-add-title = 添加配方
recipes-add-confirm = 添加
recipes-edit-title = 编辑配方
recipes-save = 存储
recipes-from-conversation-title = 将对话存储为配方
recipes-cancel = 取消
# {{name}} and {{name=default}} are syntax the user types; keep them as is.
recipes-editor-message = 在请求中写入 {"{{"}name{"}}"} 或 {"{{"}name=default{"}}"}，运行配方时会要求输入值（定时运行使用默认值）。重复方式为“每天”或“每周”时使用星期和时间。
recipes-name-placeholder = 早间新闻摘要
recipes-prompt-placeholder = 查找 5 条今天关于 {"{{"}topic=Rust{"}}"} 的新闻，并总结要点。
recipes-field-name = 名称：
recipes-field-prompt = 请求：
recipes-field-space = 空间：
recipes-field-agent = 智能体：
recipes-field-schedule = 重复：
recipes-field-weekday = 星期：
recipes-field-time = 时间：

recipes-variables-title = 运行配方“{ $name }”
recipes-variables-message = 输入要填入请求的值。
recipes-variable-label = { $name }：

recipes-notification-title = 配方“{ $name }”
recipes-notification-approval = 正在等待你批准操作。点按以打开对话。
recipes-notification-unconfirmed = 由于 1 小时内未确认该操作，已中止。点按以打开对话。
recipes-notification-finished = 配方“{ $name }”已完成
recipes-notification-open = 点按以打开对话。

recipes-menu-none = 无配方
recipes-menu-manage = 管理配方…
recipes-run-failed = 无法运行配方
recipes-run-failed-message = 未找到配方的空间，或无法启动智能体。
