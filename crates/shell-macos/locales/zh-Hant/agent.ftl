agent-external = 外部代理程式
agent-cancel = 取消
agent-list-separator = {"、"}
agent-not-found = 找不到 { $agent }（{ $program }）。請安裝並登入後再傳送一次。
agent-summarize-prompt = 摘要這個頁面。

agent-chat-picker = 代理程式
agent-chat-new = 新增代理程式
agent-chat-more = 更多
agent-chat-hidden-tabs = 隱藏的標籤頁
agent-chat-hidden-tabs-header = { $count } 個隱藏的標籤頁
agent-chat-show-hidden-tab = 在側邊欄中顯示
agent-chat-width = 代理程式寬度
agent-chat-message = 訊息
agent-chat-message-placeholder = 訊息
agent-chat-external-placeholder = 請從外部代理程式下達指示
agent-chat-send = 傳送
agent-chat-send-tooltip = 傳送（Enter）
agent-chat-stop = 停止
agent-chat-attach = 附加標籤頁
agent-chat-attach-none = 沒有可附加的標籤頁
agent-chat-detach = 移除附件
agent-chat-detach-tooltip = { $title }（按一下以移除）
agent-chat-compare-header = 要與目前標籤頁比較的標籤頁
agent-chat-compare-none = 沒有可比較的標籤頁
agent-chat-external-session = 外部代理程式連線
agent-chat-connect-external = 從外部代理程式連線…
agent-chat-subtitle-model = { $agent } · { $model }
agent-chat-copy-command = 拷貝連線指令（Claude Code）
agent-chat-copy-config = 拷貝連線設定（MCP JSON）
agent-chat-model = 模型
agent-chat-effort = 思考程度
agent-chat-effort-low = 低
agent-chat-effort-medium = 中
agent-chat-effort-high = 高
agent-chat-default-choice = 預設
agent-chat-delegate = 讓 Haiku 操作瀏覽器
agent-chat-delegate-tooltip = 對話仍使用所選模型，頁面操作則交給 Haiku 子代理程式
agent-chat-save-recipe = 從對話製作配方…
agent-chat-auto-approve = 頁面操作無須確認
agent-chat-clear = 清除對話（/clear）
agent-chat-delete = 刪除代理程式
agent-chat-external-intro =
    讓在 Noctis 外部執行的代理程式（例如 Claude Code CLI）讀取並操作「{ $space }」中的標籤頁。不會影響其他空間。

    從右上角的「…」拷貝連線指令或設定，然後在「終端機」中執行，或貼到 MCP 用戶端的設定中。代理程式只能在 Noctis 開啟時連線。確認訊息和操作記錄會顯示在此代理程式中。若要停止連線，請刪除此代理程式。
agent-chat-intro = { $agent } 可以讀取並操作「{ $space }」中的標籤頁。不會影響其他空間。
agent-chat-start = 傳送訊息即可在此空間中啟動 Claude Code 代理程式。你也可以使用右上角的按鈕選擇代理程式。
agent-chat-typing = 正在等待回覆
agent-chat-prompt-settings = 編輯快速提示詞

agent-notice-denied = Noctis 已拒絕 { $tool }（不允許瀏覽器以外的操作）
agent-notice-interrupted = 由於你使用了代理程式正在操作的標籤頁，代理程式已停止。傳送訊息即可繼續。

agent-approval-once = { $agent } 想要執行以下操作。請在允許前確認內容。
agent-approval-reason-label = 原因
agent-approval-site = { $agent } 想要在此網站上使用「{ $action }」
# Subject of the confirmations above when the agent's name is unknown.
agent-name-unknown = 代理程式
agent-approval-allow-once = 允許一次
agent-approval-allow-site = 在此網站上允許
agent-approval-read-in-column = 在代理程式欄中閱讀
agent-approval-allowed-once = 已允許（僅限這次）
agent-approval-allowed-site = 已允許（可在「網站權限」中撤銷）
agent-approval-deny = 不允許
agent-approval-denied = 未允許
agent-approval-show-tab = 顯示標籤頁

agent-risk-password-input = 在密碼欄位中輸入
agent-risk-card-input = 輸入信用卡資料
agent-risk-password-form = 送出含有密碼的表單
agent-risk-card-form = 送出含有信用卡資料的表單
agent-risk-form = 送出「{ $label }」表單（可能無法復原，例如購買或刪除）
agent-risk-button = 按下「{ $label }」（可能無法復原，例如購買或刪除）
agent-risk-frame = 在無法檢查內容的內嵌框架中按一下或按下 Return 鍵
agent-risk-fetch = 附帶 Cookie 傳送 { $method } 請求（{ $url }）
agent-risk-fetch-body = 內容（{ $length } 個字元）：
agent-risk-fetch-headers = 代理程式加入的標頭（{ $count } 個）：
agent-risk-fetch-redirect = 跟隨此請求的重新導向（無法事先知道其去向）
agent-risk-upload = 將工作檔案夾中的檔案傳給頁面（{ $files }）
agent-risk-recipient = 接收方：{ $origin }
agent-risk-in-frame = 嵌入在 { $page } 中的 { $frame } 框架內
agent-risk-devtools = 執行網頁檢閱器指令 { $method }（可讀寫 Cookie 和儲存的資料、執行指令碼或攔截請求）
agent-risk-devtools-params = 參數（{ $length } 個字元）：
agent-risk-script = 執行可讀取 Cookie 和儲存的資料、與其他網站通訊，或按下按鈕和傳送表單的指令碼
agent-risk-script-first = 在 { $site } 上執行指令碼（如果允許，此對話可繼續在此網站上執行指令碼而不再詢問，一律需要確認的指令碼除外）
agent-risk-dialog-confirm = 對網頁的詢問「{ $message }」回答「好」
agent-risk-dialog-prompt = 在網頁的輸入提示「{ $message }」中輸入「{ $text }」並回答「好」
agent-risk-script-code = 指令碼（{ $length } 個字元）：
agent-risk-network-mock = 更改與 { $url } 相符之 URL 的請求或回應（對此標籤頁造訪的所有網站生效）
agent-risk-mock-only-method = 僅限 { $method } 請求
agent-risk-mock-only-body = 僅限內文與 { $pattern } 相符的請求
agent-risk-mock-response-stage = 在伺服器回應後取代真實回應
agent-risk-mock-fail = 以網路錯誤使其失敗（{ $error }）
agent-risk-mock-status = 以狀態 { $status } 回應
agent-risk-mock-content-type = 內容類型：{ $kind }
agent-risk-mock-response-headers = 回應標頭：
agent-risk-mock-response-body = 回應內文（頁面會當作網站傳送的內容接收）：
agent-risk-mock-file = 用工作檔案夾中 { $path } 的內容回應（頁面會收到這些內容）
agent-risk-mock-redirect = 改為傳送到 { $url }
agent-risk-mock-method = 將方法改為 { $method }
agent-risk-mock-headers = 設定以下請求標頭：
agent-risk-mock-body = 將請求內文取代為：
agent-risk-extra-headers = 為此標籤頁造訪的所有網站上的每個請求加入以下標頭（直到移除）：
agent-upload-screenshot = 最後一張截圖（「{ $title }」，{ $url }）
agent-risk-upload-screenshot = 將{ $source }作為 { $name } 傳給頁面
agent-risk-init-script = 從現在起在此標籤頁打開的每個網頁和每個網站上，先於網頁本身的指令碼執行此指令碼，直到將其移除
agent-risk-text-replace = 取代此網頁以及從現在起在此標籤頁打開的每個網頁上的文字，直到將其停止：
agent-risk-text-replace-pair = 「{ $from }」→「{ $to }」
agent-risk-file-page = 在這部 Mac 上的檔案（{ $url }）中操作（網站權限不適用）
agent-risk-file-read = 讀取這部 Mac 上的檔案（{ $url }）（網站權限不適用）
agent-risk-file-frames = 也包括此頁面框架中顯示的 { $count } 個檔案：
agent-risk-frames-unchecked = 無法檢查此頁面的所有框架，因此它可能也顯示其他檔案
agent-risk-unknown-page = 在沒有網站的網頁（{ $url }）中操作（網站權限不適用）
agent-risk-cookies-read = 讀取 { $site } 的 Cookie（包括登入 Cookie）
agent-risk-cookies-change = 變更 { $site } 的 Cookie
agent-risk-heap-snapshot = 將頁面的記憶體快照儲存到工作檔案夾（可能包含頁面資料）

agent-tool-list-tabs = 列出標籤頁
agent-tool-page-snapshot = 讀取頁面結構
agent-tool-page-text = 讀取頁面文字
agent-tool-page-selection = 讀取所選文字
agent-tool-page-screenshot = 截圖
agent-tool-search-history = 搜尋瀏覽記錄
agent-tool-list-bookmarks = 檢視書籤
agent-tool-click = 按一下
agent-tool-type = 輸入
agent-tool-press-key = 按下按鍵
agent-tool-select-option = 選擇
agent-tool-scroll = 捲動
agent-tool-wait-for = 等待
agent-tool-navigate = 打開頁面
agent-tool-back = 上一頁
agent-tool-forward = 下一頁
agent-tool-reload = 重新載入
agent-tool-open-tab = 打開標籤頁
agent-tool-close-tab = 關閉標籤頁
agent-tool-fetch = 向網站傳送請求
agent-tool-upload-file = 傳遞檔案
agent-tool-batch = 執行多項操作
agent-tool-devtools-command = 網頁檢閱器指令
agent-tool-network-mock = 模擬網路請求
agent-tool-har-export = 將網路流量儲存為 HAR
agent-tool-emulate = 模擬裝置
agent-tool-hover = 游標停留
agent-tool-drag = 拖移
agent-tool-upload-image = 傳遞影像
agent-tool-network-response = 讀取網路詳細資料
agent-tool-devtools-events = 讀取網頁檢閱器事件
agent-tool-performance = 測量效能
agent-tool-cookies = 使用 Cookie
agent-tool-run = 執行程式
agent-tool-flow-start = 開始錄製流程
agent-tool-flow-save = 儲存流程
agent-tool-flow-list = 檢視流程
agent-tool-flow-run = 執行流程
agent-tool-gif-creator = 錄製 GIF
agent-tool-browser-config = 檢視瀏覽器設定
agent-tool-delegate = 讓 Haiku 操作

agent-prompts = 快速提示詞
agent-prompts-row-description = { $text }（{ $target }，{ $delivery }）
agent-prompts-add = 加入提示詞
agent-prompts-add-description = 設定名稱、提示詞、要一併傳遞的標籤頁和傳送方式，即可加入按鈕。
agent-prompts-add-button = 加入…
agent-prompts-move-up = 上移
agent-prompts-move-down = 下移
agent-prompts-edit-button = 編輯…
agent-prompts-delete = 刪除
agent-prompts-delete-ask = 刪除…
agent-prompts-delete-title = 要刪除「{ $name }」嗎？
agent-prompts-delete-message = 其按鈕將從代理程式欄中移除。
agent-prompts-add-title = 加入提示詞
agent-prompts-add-confirm = 加入
agent-prompts-edit-title = 編輯提示詞
agent-prompts-save = 儲存
agent-prompts-editor-message = 按一下按鈕會將提示詞連同目標標籤頁傳給代理程式。
agent-prompts-name-label = 名稱：
agent-prompts-text-label = 提示詞：
agent-prompts-target-label = 標籤頁：
agent-prompts-delivery-label = 動作：
agent-prompts-name-placeholder = 比較標籤頁
agent-prompts-text-placeholder = 比較附加的兩個頁面，並以表格摘要差異。

agent-prompt-target-page = 目前頁面
agent-prompt-target-page-and-other = 目前頁面和另一個標籤頁
agent-prompt-target-space-tabs = 空間中的所有標籤頁
agent-prompt-target-none = 無
agent-prompt-delivery-send = 立即傳送
agent-prompt-delivery-insert = 放入訊息欄位

# Default quick prompts, created in the UI language. The texts ask for the answer in this language.
agent-prompt-default-summarize-name = 摘要這個頁面
agent-prompt-default-summarize-text = 請用 3 到 5 行摘要這個頁面的重點，並以繁體中文（台灣）撰寫。
agent-prompt-default-explain-name = 簡單說明
agent-prompt-default-explain-text = 請以繁體中文（台灣）說明這個頁面的內容，讓沒有背景知識的人也能理解，並拆解說明專業術語。
agent-prompt-default-compare-name = 比較標籤頁
agent-prompt-default-compare-text = 請比較附加的兩個頁面，並以繁體中文（台灣）用表格整理兩者的共同點與差異。

agent-clients = 外部代理程式
agent-clients-allow-connections = 允許代理程式連線
agent-clients-allow-connections-description = 關閉後，外部代理程式無法連線（終端機中的代理程式、下方註冊的程式，以及使用拷貝的連線設定的代理程式）。在代理程式欄中對話的代理程式不受影響。
agent-clients-allow-connections-note = 關閉後，外部代理程式無法連線。代理程式欄中的代理程式不受影響。
agent-clients-default-space = 外部代理程式的連線空間
agent-clients-default-space-description = 除非在環境變數中指定了其他空間（見下方），否則外部代理程式會連線到此空間。尚未選擇時，可在第一次連線的確認中選擇，或建立代理程式專用空間。每個程式在每個空間只需允許一次。
agent-clients-connect-space = 依專案的連線空間
agent-clients-connect-space-description = 若要讓專案連線到其他空間，請在代理程式的環境變數中指定。
agent-clients-create-on-connect = { $space } - 連線時建立
agent-clients-registered = 已在 { $file } 中註冊。
agent-clients-registered-status = 已註冊
agent-clients-unregister = 取消註冊
agent-clients-registered-elsewhere = { $file } 中已註冊其他位置的 Noctis。
agent-clients-reregister = 重新註冊…
agent-clients-not-registered = 在 { $file } 中註冊 Noctis。
agent-clients-register = 註冊…
agent-clients-test-build = 測試版本中無法使用，因此你的代理設定保持不變。
agent-clients-unknown-space = 未知的空間
agent-clients-approved = { $name }（{ $space }）
agent-clients-revoke = 撤銷…
agent-clients-change-failed = 無法變更 { $client } 的設定
agent-clients-registered-title = 已在 { $client } 中註冊 Noctis
agent-clients-registered-message = 重新啟動 { $client } 即可使用（執行中的工作階段不會載入新加入的 MCP 伺服器）。首次連線時，會詢問你是否允許連線，以及要連線至哪個空間。
agent-clients-revoke-title = 要撤銷「{ $name }」的連線權限嗎？
agent-clients-revoke-message = 若已連線，將會中斷連線。對話記錄會保留。下次連線時會再次詢問你。
agent-clients-more = 更多
agent-clients-show-content = 顯示加入的內容…
agent-clients-show-in-finder = 在 Finder 中顯示
agent-clients-confirm-title = 要在 { $client } 中註冊 Noctis 嗎？
agent-clients-confirm-command = Noctis 會執行以下指令：
agent-clients-confirm-file = 將在 { $file } 加入以下內容：
agent-clients-content-title = 已加入 { $client } 的內容
agent-clients-copy = 拷貝
agent-clients-close = 關閉
agent-clients-manual-command = 請在終端機中執行此指令，然後重新啟動 { $client }。
agent-clients-manual-file = 請手動將此內容加入 { $file }（例如現有設定物件中），然後重新啟動 { $client }。

agent-client-connect-title = 「{ $name }」想要連線至 Noctis
agent-client-connect-message =
    { $path }

    若允許，它就能讀取並操作「{ $space }」空間中的標籤頁（操作確認仍會顯示在代理程式欄中）。
agent-client-connect-choose-message =
    { $path }

    若允許，它就能讀取並操作所選空間中的標籤頁（操作確認仍會顯示在代理程式欄中）。
agent-client-use-space = 使用「{ $space }」
agent-client-create-space = 建立代理程式專用空間（{ $space }）
agent-client-create-space-note = 可與你自己的標籤頁分開。登入狀態與同一設定檔的其他空間共用。
agent-client-space-failed-title = 未能連線「{ $name }」
agent-client-space-failed-message = 無法建立或儲存連線所用的空間。再次連線即可重新選擇。
agent-client-changed-message = 選擇期間程式或空間發生了變化。再次連線即可重新選擇。
agent-client-create-connect-message =
    { $path }

    將在「{ $profile }」中建立代理程式專用空間（{ $space }）並連線。若允許，它就能讀取並操作該空間中的標籤頁（操作確認仍會顯示在代理程式欄中）。登入狀態與「{ $profile }」的其他空間共用。
agent-client-create-allow = 建立並允許
agent-client-allow = 允許
agent-client-deny = 不允許
agent-client-bridge-missing = 找不到 noctis-agent
agent-client-claude-missing = 找不到 claude 指令（請安裝 Claude Code）
agent-client-home-missing = 未設定 HOME
agent-client-unreadable = 無法讀取 { $file }（未做任何變更）

agent-translate-no-translation = 回覆中沒有翻譯
agent-translate-unreadable = 無法讀取回覆
agent-translate-program-missing = 找不到 { $program }
agent-translate-launch-failed = 無法啟動 { $program }：{ $error }
agent-translate-failed = { $program } 失敗：{ $error }

agent-assistant-device-not-eligible = 這部 Mac 無法使用 Apple Intelligence。
agent-assistant-not-enabled = Apple Intelligence 已關閉。請在「系統設定」的「Apple Intelligence 與 Siri」中開啟。
agent-assistant-not-ready = Apple Intelligence 正在準備中。請稍後再試。
agent-assistant-unavailable = 無法使用 Apple Intelligence。

agent-explain-working = 正在說明…
agent-explain-continue = 交給代理程式繼續
agent-explain-unavailable =
    { $reason }
    請使用「交給代理程式繼續」，請右側的代理程式說明。
agent-explain-failed = 無法說明。{ $error }
# Replaces list markers in the explanation; include a trailing space if the language uses one.
agent-explain-bullet = •{" "}
agent-explain-chat-prompt =
    請說明此頁面的以下部分。

    { $quote }
