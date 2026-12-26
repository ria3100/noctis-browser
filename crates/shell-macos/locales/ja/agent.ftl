agent-external = 外部のエージェント
agent-cancel = キャンセル
agent-list-separator = 、
agent-not-found = { $agent }（{ $program }）が見つかりません。インストールしてサインインしてから、もう一度送ってください。
agent-summarize-prompt = このページを要約してください。

agent-chat-picker = エージェント
agent-chat-new = 新しいエージェント
agent-chat-more = その他
agent-chat-hidden-tabs = 非表示のタブ
agent-chat-hidden-tabs-header = 非表示のタブ（{ $count } 件）
agent-chat-show-hidden-tab = サイドバーに表示
agent-chat-width = エージェントの幅
agent-chat-message = メッセージ
agent-chat-message-placeholder = メッセージを入力
agent-chat-external-placeholder = 外部のエージェントの側で指示してください
agent-chat-send = 送信
agent-chat-send-tooltip = 送信（Enter）
agent-chat-stop = 停止
agent-chat-attach = タブを添付
agent-chat-attach-none = 添付できるタブがありません
agent-chat-detach = 添付を外す
agent-chat-detach-tooltip = { $title }（クリックで添付を外す）
agent-chat-compare-header = 表示中のタブと比べるタブ
agent-chat-compare-none = 比べられるタブがありません
agent-chat-external-session = 外部のエージェントの接続
agent-chat-connect-external = 外部のエージェントから接続…
agent-chat-subtitle-model = { $agent } · { $model }
agent-chat-copy-command = 接続のコマンドをコピー（Claude Code）
agent-chat-copy-config = 接続の設定をコピー（MCP の JSON）
agent-chat-model = モデル
agent-chat-effort = 思考の深さ
agent-chat-effort-low = 低
agent-chat-effort-medium = 中
agent-chat-effort-high = 高
agent-chat-default-choice = 既定
agent-chat-delegate = ブラウザの操作を Haiku に任せる
agent-chat-delegate-tooltip = 会話は選んだモデルのまま、ページの操作は Haiku のサブエージェントに任せます
agent-chat-save-recipe = この会話をレシピにする…
agent-chat-auto-approve = ページの操作を確認しない
agent-chat-clear = 会話を消去（/clear）
agent-chat-delete = エージェントを削除
agent-chat-external-intro =
    Noctis の外で動くエージェント（Claude Code の CLI など）から、「{ $space }」のタブを読んだり操作したりできるようにします。ほかのスペースには触れません。

    右上の「…」から接続のコマンドか設定をコピーし、ターミナルで実行するか、MCP クライアントの設定に貼り付けてください。Noctis を開いている間だけ接続できます。操作の確認と記録はこのエージェントに出ます。接続をやめるときは、このエージェントを削除してください。
agent-chat-intro = { $agent } が「{ $space }」のタブを読んだり操作したりできます。ほかのスペースには触れません。
agent-chat-start = メッセージを送ると、このスペースで Claude Code のエージェントを始めます。右上のボタンからエージェントを選んで始めることもできます。
agent-chat-typing = 返答を待っています
agent-chat-prompt-settings = よく使う依頼を設定

agent-notice-denied = Noctis が { $tool } を拒否しました（ブラウザの外の操作は許可していません）
agent-notice-interrupted = 操作中のタブを触ったため、エージェントを止めました。続けるときはメッセージを送ってください。

agent-approval-once = { $agent } が次の操作をしようとしています。確かめてから許可してください。
agent-approval-reason-label = 理由
agent-approval-site = { $agent } が次のサイトで「{ $action }」をしようとしています
# Subject of the confirmations above when the agent's name is unknown.
agent-name-unknown = エージェント
agent-approval-allow-once = 今回だけ許可
agent-approval-allow-site = このサイトで許可
agent-approval-read-in-column = エージェントのカラムで読む
agent-approval-allowed-once = 許可しました（この 1 回だけ）
agent-approval-allowed-site = 許可しました（サイトの許可で取り消せます）
agent-approval-deny = 許可しない
agent-approval-denied = 許可しませんでした
agent-approval-show-tab = タブを表示

agent-risk-password-input = パスワード欄への入力
agent-risk-card-input = カード情報の入力
agent-risk-password-form = パスワードを含むフォームの送信
agent-risk-card-form = カード情報を含むフォームの送信
agent-risk-form = 「{ $label }」のフォームの送信（購入・削除などの取り消せない操作かもしれません）
agent-risk-button = 「{ $label }」を押す（購入・削除などの取り消せない操作かもしれません）
agent-risk-frame = 埋め込まれたフレーム内でのクリックや Enter キーの操作（内容を確認できません）
agent-risk-fetch = Cookie を付けた { $method } の送信（{ $url }）
agent-risk-fetch-body = 送る内容（{ $length } 文字）:
agent-risk-fetch-headers = エージェントが付けたヘッダー（{ $count } 件）:
agent-risk-fetch-redirect = この送信のリダイレクトをたどる（行き先は事前に分かりません）
agent-risk-upload = 作業フォルダのファイル（{ $files }）をページに渡す
agent-risk-recipient = 渡し先: { $origin }
agent-risk-in-frame = { $page } に埋め込まれた { $frame } のフレームの中
agent-risk-devtools = Web インスペクタの命令 { $method } の実行（Cookie・保存データの読み書き、スクリプトの実行、通信の横取りができます）
agent-risk-devtools-params = パラメータ（{ $length } 文字）:
agent-risk-script = Cookie や保存データを読んだり、外部と通信したり、ボタンを押したりフォームを送信したりできるスクリプトの実行
agent-risk-script-first = { $site } でのスクリプトの実行（許可すると、この会話ではこのサイトのスクリプトを、毎回確認するものを除いて尋ねずに実行できる）
agent-risk-dialog-confirm = ページの問い「{ $message }」に OK で答える
agent-risk-dialog-prompt = ページの入力欄「{ $message }」に「{ $text }」を入力して OK で答える
agent-risk-script-code = スクリプト（{ $length } 文字）:
agent-risk-network-mock = { $url } に一致する URL の通信の書き換え（このタブで開くすべてのサイトに効きます）
agent-risk-mock-only-method = { $method } のリクエストだけ
agent-risk-mock-only-body = 本文が { $pattern } に一致するリクエストだけ
agent-risk-mock-response-stage = サーバーの応答の後に、本当の応答を置き換える
agent-risk-mock-fail = 通信エラーで失敗させる（{ $error }）
agent-risk-mock-status = ステータス { $status } で応答する
agent-risk-mock-content-type = コンテンツの種類: { $kind }
agent-risk-mock-response-headers = 応答のヘッダー:
agent-risk-mock-response-body = 応答の本文（ページはサイトから届いたものとして受け取ります）:
agent-risk-mock-file = 作業フォルダの { $path } の内容で応答する（ページがその内容を受け取ります）
agent-risk-mock-redirect = 代わりに { $url } へ送る
agent-risk-mock-method = メソッドを { $method } に変える
agent-risk-mock-headers = 次のリクエストヘッダーを設定する:
agent-risk-mock-body = リクエストの本文を次に置き換える:
agent-risk-extra-headers = このタブで開くすべてのサイトのすべてのリクエストに次のヘッダーを付ける（外すまで）:
agent-upload-screenshot = 最後のスクリーンショット（「{ $title }」{ $url }）
agent-risk-upload-screenshot = { $source }を { $name } としてページに渡す
agent-risk-init-script = このタブでこれから開くすべてのページとサイトで、ページのスクリプトより先にこのスクリプトを実行する（削除するまで）
agent-risk-text-replace = このページと、このタブでこれから開くすべてのページの文字を置き換える（止めるまで）:
agent-risk-text-replace-pair = 「{ $from }」→「{ $to }」
agent-risk-file-page = この Mac のファイル（{ $url }）での操作（サイトの許可の対象外）
agent-risk-file-read = この Mac のファイル（{ $url }）の読み取り（サイトの許可の対象外）
agent-risk-file-frames = このページのフレームに表示されている { $count } 件のファイルも対象：
agent-risk-frames-unchecked = このページのフレームをすべては確認できなかったため、ほかのファイルも表示されている可能性あり
agent-risk-unknown-page = サイトのないページ（{ $url }）での操作（サイトの許可の対象外）
agent-risk-cookies-read = { $site } の Cookie を読む（ログインの Cookie を含みます）
agent-risk-cookies-change = { $site } の Cookie を変更する
agent-risk-heap-snapshot = ページのメモリのスナップショットを作業フォルダに保存する（ページのデータを含むことがあります）

agent-tool-list-tabs = タブの一覧を見る
agent-tool-page-snapshot = ページの構造を読む
agent-tool-page-text = ページの文字を読む
agent-tool-page-selection = 選択した文字を読む
agent-tool-page-screenshot = 画面を撮る
agent-tool-search-history = 履歴を検索
agent-tool-list-bookmarks = ブックマークを見る
agent-tool-click = クリック
agent-tool-type = 入力
agent-tool-press-key = キーを押す
agent-tool-select-option = 選択
agent-tool-scroll = スクロール
agent-tool-wait-for = 待つ
agent-tool-navigate = ページを開く
agent-tool-back = 戻る
agent-tool-forward = 進む
agent-tool-reload = 再読み込み
agent-tool-open-tab = タブを開く
agent-tool-close-tab = タブを閉じる
agent-tool-fetch = サイトに問い合わせる
agent-tool-upload-file = ファイルを渡す
agent-tool-batch = まとめて操作
agent-tool-devtools-command = インスペクタの命令
agent-tool-network-mock = 通信のモック
agent-tool-har-export = 通信を HAR に保存
agent-tool-emulate = 端末をエミュレート
agent-tool-hover = ポインタを重ねる
agent-tool-drag = ドラッグ
agent-tool-upload-image = 画像を渡す
agent-tool-network-response = 通信の詳細を読む
agent-tool-devtools-events = インスペクタのイベントを読む
agent-tool-performance = パフォーマンスを計測
agent-tool-cookies = Cookie を使う
agent-tool-run = プログラムを実行
agent-tool-flow-start = 手順の記録を始める
agent-tool-flow-save = 手順を保存
agent-tool-flow-list = 手順の一覧を見る
agent-tool-flow-run = 手順を実行
agent-tool-gif-creator = GIF を録画
agent-tool-browser-config = ブラウザの設定を見る
agent-tool-delegate = Haiku に操作を任せる

agent-prompts = よく使う依頼
agent-prompts-row-description = { $text }（{ $target }・{ $delivery }）
agent-prompts-add = 依頼を追加
agent-prompts-add-description = 名前・依頼の文・一緒に渡すタブ・送り方を決めて、ボタンを足します。
agent-prompts-add-button = 追加…
agent-prompts-move-up = 上へ
agent-prompts-move-down = 下へ
agent-prompts-edit-button = 編集…
agent-prompts-delete = 削除
agent-prompts-delete-ask = 削除…
agent-prompts-delete-title = 「{ $name }」を削除しますか？
agent-prompts-delete-message = エージェントのカラムからこのボタンがなくなります。
agent-prompts-add-title = 依頼を追加
agent-prompts-add-confirm = 追加
agent-prompts-edit-title = 依頼を編集
agent-prompts-save = 保存
agent-prompts-editor-message = ボタンを押すと、依頼の文を対象のタブと一緒にエージェントに渡します。
agent-prompts-name-label = 名前:
agent-prompts-text-label = 依頼の文:
agent-prompts-target-label = 対象:
agent-prompts-delivery-label = 送り方:
agent-prompts-name-placeholder = タブを比べて
agent-prompts-text-placeholder = 添付した 2 つのページを比べて、違いを表にまとめてください。

agent-prompt-target-page = 表示中のページ
agent-prompt-target-page-and-other = 表示中のページともう 1 つのタブ
agent-prompt-target-space-tabs = スペースのタブすべて
agent-prompt-target-none = なし
agent-prompt-delivery-send = すぐ送る
agent-prompt-delivery-insert = 入力欄に入れる

agent-prompt-default-summarize-name = このページを要約して
agent-prompt-default-summarize-text = このページの要点を 3〜5 行で要約してください。ページが日本語でなければ、日本語で要約してください。
agent-prompt-default-explain-name = わかりやすく説明して
agent-prompt-default-explain-text = このページの内容を、前提知識がなくてもわかるように、専門用語をかみ砕いて説明してください。
agent-prompt-default-compare-name = タブを比べて
agent-prompt-default-compare-text = 添付した 2 つのページを比べて、共通点と違いを表にまとめてください。

agent-clients = 外部のエージェント
agent-clients-allow-connections = エージェントの接続を許可する
agent-clients-allow-connections-description = オフにすると、外部のエージェントは接続できません（ターミナルのエージェント、下で登録したプログラム、コピーした接続設定を使うもの）。エージェントのカラムで話すエージェントは影響を受けません。
agent-clients-allow-connections-note = オフにすると、外部のエージェントは接続できません。エージェントのカラムのエージェントは影響を受けません。
agent-clients-default-space = 外部のエージェントの接続先
agent-clients-default-space-description = 外部のエージェントは、環境変数でほかのスペースを指定しない限り（下を参照）、このスペースに接続します。まだ選んでいないときは、最初の接続の確認で選ぶか、エージェント用のスペースを作れます。接続の許可は、プログラムごと・スペースごとに一度だけ求めます。
agent-clients-connect-space = プロジェクトごとの接続先
agent-clients-connect-space-description = プロジェクトごとに別のスペースへつなぐには、エージェントの環境変数で指定します。
agent-clients-create-on-connect = { $space } - 接続時に作成
agent-clients-registered = { $file } に登録済みです。
agent-clients-registered-status = 登録済み
agent-clients-unregister = 登録を解除
agent-clients-registered-elsewhere = { $file } に別の場所の Noctis が登録されています。
agent-clients-reregister = 登録し直す…
agent-clients-not-registered = { $file } に Noctis を登録します。
agent-clients-register = 登録…
agent-clients-test-build = 試験用のビルドでは使えません。エージェントの設定は変更されません。
agent-clients-unknown-space = （不明なスペース）
agent-clients-approved = { $name }（{ $space }）
agent-clients-revoke = 取り消す…
agent-clients-change-failed = { $client } の設定を変えられませんでした
agent-clients-registered-title = { $client } に Noctis を登録しました
agent-clients-registered-message = { $client } を起動し直すと使えます（起動中のセッションは新しく追加した MCP サーバーを読み込みません）。最初につないだときに、接続を許可するかとつなぐスペースを尋ねます。
agent-clients-revoke-title = 「{ $name }」の接続の許可を取り消しますか？
agent-clients-revoke-message = つないでいれば切ります。会話の記録は残ります。次につないだときに、もう一度尋ねます。
agent-clients-more = その他
agent-clients-show-content = 追加した内容を表示…
agent-clients-show-in-finder = Finder で表示
agent-clients-confirm-title = { $client } に Noctis を登録しますか？
agent-clients-confirm-command = 次のコマンドを実行します:
agent-clients-confirm-file = { $file } に次の内容を追加します:
agent-clients-content-title = { $client } に追加した内容
agent-clients-copy = コピー
agent-clients-close = 閉じる
agent-clients-manual-command = ターミナルでこのコマンドを実行してから、{ $client } を起動し直してください。
agent-clients-manual-file = { $file } にこの内容を手で追加してから（既存の設定のオブジェクトの中など）、{ $client } を起動し直してください。

agent-client-connect-title = 「{ $name }」が Noctis に接続しようとしています
agent-client-connect-message =
    { $path }

    許可すると、「{ $space }」スペースのタブを読んだり操作したりできます（操作の確認は、これまでどおりエージェントのカラムに出ます）。
agent-client-connect-choose-message =
    { $path }

    許可すると、選んだスペースのタブを読んだり操作したりできます（操作の確認は、これまでどおりエージェントのカラムに出ます）。
agent-client-use-space = 「{ $space }」を使う
agent-client-create-space = エージェント用のスペースを作る（{ $space }）
agent-client-create-space-note = 自分のタブと分けられます。ログイン状態は同じプロファイルのスペースと共有します。
agent-client-space-failed-title = 「{ $name }」を接続できませんでした
agent-client-space-failed-message = 接続先のスペースを作成または保存できませんでした。もう一度接続すると、選び直せます。
agent-client-changed-message = 選んでいる間にプログラムかスペースが変わりました。もう一度接続すると、選び直せます。
agent-client-create-connect-message =
    { $path }

    「{ $profile }」に、エージェント用のスペース（{ $space }）を作って接続します。許可すると、そのスペースのタブを読んだり操作したりできます（操作の確認は、これまでどおりエージェントのカラムに出ます）。ログイン状態は「{ $profile }」のほかのスペースと共有します。
agent-client-create-allow = 作って許可
agent-client-allow = 許可
agent-client-deny = 許可しない
agent-client-bridge-missing = noctis-agent が見つかりません
agent-client-claude-missing = claude コマンドが見つかりません（Claude Code を入れてください）
agent-client-home-missing = HOME が設定されていません
agent-client-unreadable = { $file } を読めませんでした（書き換えていません）

agent-translate-no-translation = 返事に訳文がありません
agent-translate-unreadable = 返事を読めません
agent-translate-program-missing = { $program } が見つかりません
agent-translate-launch-failed = { $program } を起動できません: { $error }
agent-translate-failed = { $program } が失敗しました: { $error }

agent-assistant-device-not-eligible = この Mac では Apple Intelligence を使えません。
agent-assistant-not-enabled = Apple Intelligence が切ってあります。システム設定の「Apple Intelligence と Siri」で入れてください。
agent-assistant-not-ready = Apple Intelligence の準備中です。しばらくしてから試してください。
agent-assistant-unavailable = Apple Intelligence を使えません。

agent-explain-working = 解説しています…
agent-explain-continue = エージェントで続ける
agent-explain-unavailable =
    { $reason }
    「エージェントで続ける」で、右のエージェントに解説を頼めます。
agent-explain-failed = 解説できませんでした。{ $error }
agent-explain-bullet = ・
agent-explain-chat-prompt =
    このページの次の部分を説明してください。

    { $quote }
