
spaces-new-tab-in-named-space = 在「{ $name }」中打開新標籤頁
spaces-new-tab-row = 新增標籤頁
# VoiceOver label of a space heading; pressing it makes the space current.
spaces-header-accessibility = { $name }，空間
spaces-profile-name-accessibility = { $name }，設定檔
spaces-collapse = 收合「{ $name }」
spaces-expand = 展開「{ $name }」
spaces-strip = 空間
spaces-strip-profile = { $profile }（{ $spaces }）
spaces-strip-item =
    { $mark ->
        [busy] { $name }，正在執行
        [attention] { $name }，需要注意
        [unread] { $name }，未讀通知
       *[none] { $name }
    }
spaces-new-title = 新增空間
spaces-create = 建立
spaces-edit-title = 編輯空間
spaces-save = 儲存
spaces-cancel = 取消
spaces-editor-description = 同一設定檔中的空間會共用登入狀態（Cookie）、瀏覽記錄和書籤。
spaces-editor-name = 名稱：
spaces-editor-name-placeholder = 工作
spaces-editor-key = 鍵：
spaces-editor-new-tab-agent = 新標籤頁中的代理程式：
spaces-new-tab-default =
    { $setting ->
        [open] 預設（打開）
       *[dont-open] 預設（不打開）
    }
spaces-new-tab-open = 打開
spaces-new-tab-dont-open = 不打開
spaces-editor-key-note =
    可使用小寫字母、數字、- 和 _。
    用於工作資料夾（~/.noctis/…），並與設定檔的鍵一起用於外部代理程式的 NOCTIS_CONNECT_SPACE（設定檔/空間）。
spaces-editor-key-taken = 此鍵已被其他空間使用。
spaces-editor-key-folder-exists = 已存在使用此鍵的工作資料夾。
spaces-key-invalid = 只能使用小寫英文字母、數字、- 和 _。
spaces-key-leading-dash = 鍵不能以 - 開頭。
spaces-key-too-long = 鍵最多 { $max } 個字元。
spaces-space-key-help = 空間的鍵說明
spaces-profile-key-help = 設定檔的鍵說明

spaces-delete-last = 無法刪除最後一個空間
spaces-delete-title = 要刪除「{ $name }」嗎？
spaces-delete-description = 此空間的標籤頁會關閉，執行中的終端機會結束，對話和配方會刪除。設定檔「{ $profile }」也會連同其 Cookie、網站資料、瀏覽記錄和書籤一起刪除。工作資料夾會保留。此動作無法復原。
spaces-delete-description-keep-data = 此空間的標籤頁會關閉，執行中的終端機會結束，對話和配方會刪除。Cookie、網站資料、瀏覽記錄和書籤由其他空間共用，因此會保留。工作資料夾會保留。此動作無法復原。
spaces-delete = 刪除
spaces-delete-changed-title = 未刪除「{ $name }」
spaces-delete-changed-message = 確認期間內容發生了變化。再次刪除即可查看目前內容。

spaces-show-working-folder = 在 Finder 中顯示工作資料夾
spaces-profile-menu = 設定檔
spaces-working-folder-failed = 無法建立工作資料夾
spaces-key-change-failed = 無法變更鍵
spaces-key-change-folder-exists = { $path } 已有項目，因此未重新命名工作資料夾。鍵未變更。
spaces-key-change-move-failed = 無法重新命名工作資料夾，因此鍵未變更：{ $error }
spaces-key-change-save-failed = 無法儲存變更，因此已將工作資料夾還原，鍵未變更：{ $error }
spaces-key-change-restore-failed = 無法儲存變更，也無法還原工作資料夾。工作資料夾目前位於 { $path }。（{ $error }）
spaces-space-in-profile = { $space }（{ $profile }）
spaces-profile-label = 設定檔：
spaces-new-profile = 新增設定檔
spaces-profile-name-label = 設定檔名稱：
spaces-profile-key-label = 設定檔的鍵：
spaces-profile-name-placeholder = 工作
spaces-profile-key-note =
    可使用小寫字母、數字、- 和 _。
    用於存放其空間工作資料夾的資料夾（~/.noctis/…），以及 NOCTIS_CONNECT_SPACE 的前半部分。
spaces-profile-key-taken = 此鍵已被其他設定檔使用。
spaces-profile-key-folder-exists = ~/.noctis 中已有使用此鍵的資料夾。
spaces-profile-edit-title = 編輯設定檔
spaces-profile-editor-description = 此設定檔中的空間：{ $spaces }。它們共用登入狀態（Cookie）、瀏覽記錄和書籤。
spaces-profile-delete-last = 無法刪除最後一個設定檔
spaces-profile-delete-title = 要刪除設定檔「{ $name }」嗎？
spaces-profile-delete-description =
    { $count ->
       *[other] 空間 { $spaces } 會連同其標籤頁、對話和配方一起刪除，執行中的終端機會結束。
    }設定檔的 Cookie、網站資料、瀏覽記錄和書籤也會刪除。工作資料夾會保留。此動作無法復原。
