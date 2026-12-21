window-toolbar-address = 位址
window-toolbar-navigation = 顯示或隱藏標籤頁、上一頁、下一頁、重新載入
window-toggle-tabs = 顯示或隱藏標籤頁
window-back = 上一頁
window-forward = 下一頁
window-reload = 重新載入
window-stop-loading = 停止載入
window-agent = 代理程式
window-agent-open = 打開代理程式
window-agent-close = 關閉代理程式

window-new-tab = 新增標籤頁
window-new-tab-label = 新增標籤頁
window-new-window = 新增視窗
window-history = 瀏覽記錄
window-bookmarks = 書籤
window-downloads = 下載項目
window-settings = 設定…
window-responsive-design-mode = 回應式設計模式
window-show-web-inspector = 顯示網頁檢閱器
window-terminal = 終端機
window-more = 更多
window-zoom = 縮放
window-zoom-out = 縮小
window-zoom-in = 放大
window-full-screen = 全螢幕

window-address-placeholder = 搜尋或輸入網站名稱
window-address-placeholder-private = 私密瀏覽 — 搜尋或輸入網站名稱
window-fill-password-help = 填寫密碼
window-fill-password-title = 填寫 { $host } 的密碼
window-fill-password-message = 按住 Control 鍵點按使用者名稱欄位，然後選擇「自動填寫」›「密碼⋯」，即可填寫儲存在「密碼」App 中的密碼。
window-fill-password = 填寫
window-fill-password-no-field = 此頁面沒有可填寫的密碼欄位。
window-reader-mode = 閱讀器模式
window-translate = 翻譯
window-ad-blocking = 廣告阻擋
window-add-bookmark = 加入書籤
window-secure-connection = 安全連線
window-translate-page = 翻譯頁面
window-translating = 正在翻譯（按一下以顯示原文）
window-show-original = 顯示原文
window-blocker-off = 未在 { $domain } 上阻擋（按一下以阻擋）
window-blocker-on = 正在 { $domain } 上阻擋廣告和追蹤器（按一下以停止）
window-popups-blocked = 已阻擋此頁面的彈出式視窗
window-popups-open = 開啟 { $url }
window-popups-always-allow = 一律允許 { $site } 的彈出式視窗

# Inserted as { $what } into the site permission prompt, e.g. "example.com wants to use your camera".
window-permission-camera = 你的相機
window-permission-microphone = 你的麥克風
window-permission-camera-and-microphone = 你的相機和麥克風
window-permission-location = 你的位置

# File name for a PDF export of a page without a title.
window-pdf-default-name = 頁面

window-open-link-in-new-tab = 在新標籤頁中打開連結
window-open-link-in-private-window = 在私密視窗中打開連結
window-open-image-in-new-tab = 在新標籤頁中打開影像

window-find-placeholder = 在頁面中尋找
window-find-previous = 尋找上一個（⇧⌘G）
window-find-next = 尋找下一個（⌘G）
window-find-close = 關閉（Esc）

window-search = 搜尋
window-palette-placeholder = 搜尋標籤頁、指令、書籤和瀏覽記錄
window-palette-open-hint = ↩ 新標籤頁   ⇧↩ 目前標籤頁   ⌥↩ Split View   ⌘↩ 預覽
window-palette-private = 私密
window-palette-tab = 標籤頁 · { $space }
window-palette-search = 使用 { $engine } 搜尋「{ $query }」
window-palette-open = 打開 { $url }
window-palette-ask =
    { $known ->
        [yes] 針對此頁面詢問 { $agent }：{ $query }
       *[no] 針對此頁面詢問代理程式：{ $query }
    }
window-palette-terminal = 在新終端機中執行「{ $command }」

window-new-tab-page-placeholder = 使用 { $engine } 搜尋或輸入 URL
window-new-tab-page-add-shortcut = 加入捷徑
window-new-tab-page-edit-shortcut = 編輯捷徑
window-new-tab-page-edit-shortcut-menu = 編輯捷徑…
window-new-tab-page-delete = 刪除
window-new-tab-page-done = 完成
window-new-tab-page-cancel = 取消
window-new-tab-page-name = 名稱

window-ai-summarize-page =
    { $known ->
        [yes] 使用 { $agent } 摘要此頁面
       *[no] 使用代理程式摘要此頁面
    }
window-ai-ask-about-page =
    { $known ->
        [yes] 針對此頁面詢問 { $agent }
       *[no] 針對此頁面詢問代理程式
    }
window-ai-explain-selection-inline = 在此說明所選內容
window-ai-explain-selection =
    { $known ->
        [yes] 請 { $agent } 說明所選內容
       *[no] 請代理程式說明所選內容
    }
# Sent to the agent as the user's message, followed by the quoted selection.
window-ai-explain-selection-prompt = 請說明此頁面的以下部分。

window-peek-open-in-tab = 在標籤頁中打開
window-peek-close = 關閉預覽
window-peek-close-tooltip = 關閉預覽（Esc）
window-peek-link = 預覽連結

# Device name in the responsive design mode menu, e.g. "iPad Air 11-inch".
window-responsive-device-size = { $model } { $inches } 吋
window-responsive-rotate = 旋轉
window-responsive-scale = 螢幕縮放比例（devicePixelRatio）
window-responsive-iphone-user-agent = iPhone 使用者代理程式
window-responsive-done = 完成
window-responsive-custom = 自訂

window-theme-system = 與系統相同
window-theme-light = 淺色
window-theme-dark = 深色
window-translation-engine-system = macOS 翻譯（裝置上）
window-translation-engine-claude = Claude Code
window-translation-engine-agy = Antigravity

window-split-divider = Split View 寬度
window-split-view = Split View
window-split-stop = 結束 Split View
window-split-with-current = 與目前標籤頁以 Split View 顯示
window-tab-reload = 重新載入
window-tab-duplicate = 複製標籤頁
window-tab-copy-url = 拷貝 URL
window-tab-add-bookmark = 加入書籤
window-tab-remove-bookmark = 移除書籤
window-sleep-tab = 讓標籤頁進入睡眠
window-close-tab = 關閉標籤頁
window-agent-approval-title = 代理程式確認
window-agent-approval-site = { $agent } 想在 { $site } 上「{ $action }」
window-agent-approval-risk = { $agent } 想執行以下操作：{ $reason }
window-find-case-sensitive = 區分大小寫
window-copied-page-url = 已拷貝頁面 URL
window-copied-markdown-link = 已拷貝 Markdown 連結
screenshot-select-hint = 拖移以選擇區域。按下 Esc 取消。
screenshot-saved = 已拷貝截圖並儲存到「{ $folder }」
screenshot-copied = 已拷貝截圖
screenshot-failed = 無法截圖
# File name of a screenshot; date and time come as 2026-12-19 and 16.40.12.
screenshot-file-name = 截圖 { $date } { $time }
