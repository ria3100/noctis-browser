window-toolbar-address = 地址
window-toolbar-navigation = 显示或隐藏标签页、返回、前进、重新载入
window-toggle-tabs = 显示或隐藏标签页
window-back = 返回
window-forward = 前进
window-reload = 重新载入
window-stop-loading = 停止载入
window-agent = 智能体
window-agent-open = 打开智能体
window-agent-close = 关闭智能体

window-new-tab = 新建标签页
window-new-tab-label = 新标签页
window-new-window = 新建窗口
window-history = 历史记录
window-bookmarks = 书签
window-downloads = 下载项
window-settings = 设置…
window-responsive-design-mode = 响应式设计模式
window-show-web-inspector = 显示网页检查器
window-terminal = 终端
window-more = 更多
window-zoom = 缩放
window-zoom-out = 缩小
window-zoom-in = 放大
window-full-screen = 全屏幕

window-address-placeholder = 搜索或输入网站名称
window-address-placeholder-private = 无痕浏览 — 搜索或输入网站名称
window-fill-password-help = 填充密码
window-fill-password-title = 填充 { $host } 的密码
window-fill-password-message = 按住 Control 键点按用户名栏，然后选取“自动填充”›“密码…”，即可填充存储在“密码”App 中的密码。
window-fill-password = 填充
window-fill-password-no-field = 此页面没有可填充的密码栏。
window-reader-mode = 阅读器模式
window-translate = 翻译
window-ad-blocking = 广告拦截
window-add-bookmark = 添加书签
window-secure-connection = 安全连接
window-translate-page = 翻译页面
window-translating = 正在翻译（点按以显示原文）
window-show-original = 显示原文
window-blocker-off = 未在 { $domain } 上拦截（点按以拦截）
window-blocker-on = 正在 { $domain } 上拦截广告和跟踪器（点按以停止）
window-popups-blocked = 已阻止此页面的弹出式窗口
window-popups-open = 打开 { $url }
window-popups-always-allow = 始终允许 { $site } 的弹出式窗口

# Inserted as { $what } into the site permission prompt, e.g. "example.com wants to use your camera".
window-permission-camera = 你的摄像头
window-permission-microphone = 你的麦克风
window-permission-camera-and-microphone = 你的摄像头和麦克风
window-permission-location = 你的位置

# File name for a PDF export of a page without a title.
window-pdf-default-name = 页面

window-open-link-in-new-tab = 在新标签页中打开链接
window-open-link-in-private-window = 在无痕浏览窗口中打开链接
window-open-image-in-new-tab = 在新标签页中打开图像

window-find-placeholder = 在页面中查找
window-find-previous = 查找上一个（⇧⌘G）
window-find-next = 查找下一个（⌘G）
window-find-close = 关闭（Esc）

window-search = 搜索
window-palette-placeholder = 搜索标签页、命令、书签和历史记录
window-palette-open-hint = ↩ 新标签页   ⇧↩ 当前标签页   ⌥↩ 分屏浏览   ⌘↩ 预览
window-palette-private = 无痕
window-palette-tab = 标签页 · { $space }
window-palette-search = 用 { $engine } 搜索“{ $query }”
window-palette-open = 打开 { $url }
window-palette-ask =
    { $known ->
        [yes] 向 { $agent } 询问此页面：{ $query }
       *[no] 向智能体询问此页面：{ $query }
    }
window-palette-terminal = 在新终端中运行“{ $command }”

window-new-tab-page-placeholder = 用 { $engine } 搜索或输入 URL
window-new-tab-page-add-shortcut = 添加快捷方式
window-new-tab-page-edit-shortcut = 编辑快捷方式
window-new-tab-page-edit-shortcut-menu = 编辑快捷方式…
window-new-tab-page-delete = 删除
window-new-tab-page-done = 完成
window-new-tab-page-cancel = 取消
window-new-tab-page-name = 名称

window-ai-summarize-page =
    { $known ->
        [yes] 用 { $agent } 总结此页面
       *[no] 用智能体总结此页面
    }
window-ai-ask-about-page =
    { $known ->
        [yes] 向 { $agent } 询问此页面
       *[no] 向智能体询问此页面
    }
window-ai-explain-selection-inline = 在此解释所选内容
window-ai-explain-selection =
    { $known ->
        [yes] 让 { $agent } 解释所选内容
       *[no] 让智能体解释所选内容
    }
# Sent to the agent as the user's message, followed by the quoted selection.
window-ai-explain-selection-prompt = 解释此页面的以下部分。

window-peek-open-in-tab = 在标签页中打开
window-peek-close = 关闭预览
window-peek-close-tooltip = 关闭预览（Esc）
window-peek-link = 预览链接

# Device name in the responsive design mode menu, e.g. "iPad Air 11-inch".
window-responsive-device-size = { $model } { $inches } 英寸
window-responsive-rotate = 旋转
window-responsive-scale = 屏幕缩放比例（devicePixelRatio）
window-responsive-iphone-user-agent = iPhone 用户代理
window-responsive-done = 完成
window-responsive-custom = 自定

window-theme-system = 跟随系统
window-theme-light = 浅色
window-theme-dark = 深色
window-translation-engine-system = macOS 翻译（设备端）
window-translation-engine-claude = Claude Code
window-translation-engine-agy = Antigravity

window-split-divider = 分屏浏览宽度
window-split-view = 分屏浏览
window-split-stop = 退出分屏浏览
window-split-with-current = 与当前标签页分屏浏览
window-tab-reload = 重新载入
window-tab-duplicate = 复制标签页
window-tab-copy-url = 拷贝 URL
window-tab-add-bookmark = 添加书签
window-tab-remove-bookmark = 移除书签
window-sleep-tab = 让标签页休眠
window-close-tab = 关闭标签页
window-agent-approval-title = 智能体确认
window-agent-approval-site = { $agent } 想在 { $site } 上“{ $action }”
window-agent-approval-risk = { $agent } 想执行以下操作：{ $reason }
window-find-case-sensitive = 区分大小写
window-copied-page-url = 已拷贝页面 URL
window-copied-markdown-link = 已拷贝 Markdown 链接
screenshot-select-hint = 拖移以选择区域。按下 Esc 取消。
screenshot-saved = 已拷贝截屏并存储到“{ $folder }”
screenshot-copied = 已拷贝截屏
screenshot-failed = 无法截屏
# File name of a screenshot; date and time come as 2026-12-19 and 16.40.12.
screenshot-file-name = 截屏 { $date } { $time }
