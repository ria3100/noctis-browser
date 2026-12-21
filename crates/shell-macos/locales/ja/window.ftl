window-toolbar-address = アドレス
window-toolbar-navigation = タブを表示 / 隠す・戻る・進む・再読み込み
window-toggle-tabs = タブを表示 / 隠す
window-back = 戻る
window-forward = 進む
window-reload = 再読み込み
window-stop-loading = 読み込みを中止
window-agent = エージェント
window-agent-open = エージェントを開く
window-agent-close = エージェントを閉じる

window-new-tab = 新規タブ
window-new-tab-label = 新しいタブ
window-new-window = 新規ウィンドウ
window-history = 履歴
window-bookmarks = ブックマーク
window-downloads = ダウンロード
window-settings = 設定…
window-responsive-design-mode = レスポンシブデザインモード
window-show-web-inspector = Web インスペクタを表示
window-terminal = ターミナル
window-more = その他
window-zoom = ズーム
window-zoom-out = 縮小
window-zoom-in = 拡大
window-full-screen = フルスクリーン

window-address-placeholder = 検索または Web サイト名を入力
window-address-placeholder-private = プライベートブラウズ — 検索または Web サイト名を入力
window-fill-password-help = パスワードを入力
window-fill-password-title = { $host } のパスワードを入力
window-fill-password-message = ユーザー名の欄を右クリックして「自動入力」›「パスワード…」を選ぶと、パスワードアプリに保存したパスワードを入力できます。
window-fill-password = 入力
window-fill-password-no-field = このページに入力できるパスワードの欄がありません。
window-reader-mode = リーダーモード
window-translate = 翻訳
window-ad-blocking = 広告ブロック
window-add-bookmark = ブックマークに追加
window-secure-connection = 安全な接続
window-translate-page = ページを翻訳
window-translating = 翻訳しています（押すと原文に戻す）
window-show-original = 原文を表示
window-blocker-off = { $domain } ではブロックしていません（押すとブロックする）
window-blocker-on = { $domain } で広告とトラッカーをブロックしています（押すと止める）
window-popups-blocked = このページのポップアップをブロックしました
window-popups-open = { $url } を開く
window-popups-always-allow = { $site } のポップアップを常に許可

window-permission-camera = カメラ
window-permission-microphone = マイク
window-permission-camera-and-microphone = カメラとマイク
window-permission-location = 位置情報

window-pdf-default-name = ページ

window-open-link-in-new-tab = リンクを新しいタブで開く
window-open-link-in-private-window = リンクをプライベートウィンドウで開く
window-open-image-in-new-tab = 画像を新しいタブで開く

window-find-placeholder = ページ内を検索
window-find-previous = 前を検索（⇧⌘G）
window-find-next = 次を検索（⌘G）
window-find-close = 閉じる（esc）

window-search = 検索
window-palette-placeholder = タブ、コマンド、ブックマーク、履歴を検索
window-palette-open-hint = ↩ 新しいタブ   ⇧↩ このタブ   ⌥↩ Split View   ⌘↩ プレビュー
window-palette-private = プライベート
window-palette-tab = タブ · { $space }
window-palette-search = { $engine } で「{ $query }」を検索
window-palette-open = { $url } を開く
window-palette-ask =
    { $known ->
        [yes] このページについて { $agent } に質問: { $query }
       *[no] このページについてエージェントに質問: { $query }
    }
window-palette-terminal = 「{ $command }」を新しいターミナルで実行

window-new-tab-page-placeholder = { $engine } で検索、または URL を入力
window-new-tab-page-add-shortcut = ショートカットを追加
window-new-tab-page-edit-shortcut = ショートカットを編集
window-new-tab-page-edit-shortcut-menu = ショートカットを編集…
window-new-tab-page-delete = 削除
window-new-tab-page-done = 完了
window-new-tab-page-cancel = キャンセル
window-new-tab-page-name = 名前

window-ai-summarize-page =
    { $known ->
        [yes] このページを { $agent } で要約
       *[no] このページをエージェントで要約
    }
window-ai-ask-about-page =
    { $known ->
        [yes] このページについて { $agent } に質問
       *[no] このページについてエージェントに質問
    }
window-ai-explain-selection-inline = 選択した部分をその場で解説
window-ai-explain-selection =
    { $known ->
        [yes] 選択した部分を { $agent } に説明してもらう
       *[no] 選択した部分をエージェントに説明してもらう
    }
window-ai-explain-selection-prompt = このページの次の部分を説明してください。

window-peek-open-in-tab = タブで開く
window-peek-close = プレビューを閉じる
window-peek-close-tooltip = プレビューを閉じる（Esc）
window-peek-link = リンクをプレビュー

window-responsive-device-size = { $model } { $inches } インチ
window-responsive-rotate = 縦横を切り替える
window-responsive-scale = 画面の倍率（devicePixelRatio）
window-responsive-iphone-user-agent = iPhone の User Agent
window-responsive-done = 終了
window-responsive-custom = カスタム

window-theme-system = システムに合わせる
window-theme-light = ライト
window-theme-dark = ダーク
window-translation-engine-system = macOS の翻訳（端末内）
window-translation-engine-claude = Claude Code
window-translation-engine-agy = Antigravity

window-split-divider = Split View の幅
window-split-view = Split View
window-split-stop = Split View をやめる
window-split-with-current = 表示中のタブと Split View
window-tab-reload = 再読み込み
window-tab-duplicate = タブを複製
window-tab-copy-url = URL をコピー
window-tab-add-bookmark = ブックマークに追加
window-tab-remove-bookmark = ブックマークから削除
window-sleep-tab = タブをスリープ
window-close-tab = タブを閉じる
window-agent-approval-title = エージェントの確認
window-agent-approval-site = { $agent } が { $site } で「{ $action }」をしようとしています
window-agent-approval-risk = { $agent } が次の操作をしようとしています: { $reason }
window-find-case-sensitive = 大文字と小文字を区別
window-copied-page-url = ページの URL をコピーしました
window-copied-markdown-link = Markdown のリンクをコピーしました
screenshot-select-hint = ドラッグして範囲を選択（esc で取り消し）
screenshot-saved = スクリーンショットをコピーし「{ $folder }」に保存しました
screenshot-copied = スクリーンショットをコピーしました
screenshot-failed = スクリーンショットを撮れませんでした
# File name of a screenshot; date and time come as 2026-12-19 and 16.40.12.
screenshot-file-name = スクリーンショット { $date } { $time }
