spaces-personal = Personal
spaces-main = メイン

spaces-new-tab = 新しいタブ
spaces-new-space = 新しいスペース…
spaces-new-tab-in-named-space = 「{ $name }」に新しいタブを開く
spaces-header-accessibility = { $name }、スペース
spaces-collapse = 「{ $name }」をたたむ
spaces-expand = 「{ $name }」を開く
spaces-strip = スペース
spaces-strip-profile = { $profile }（{ $spaces }）
spaces-strip-item =
    { $mark ->
        [busy] { $name }、作業中
        [attention] { $name }、要確認
        [unread] { $name }、未読の通知
       *[none] { $name }
    }
spaces-edit-menu = スペースを編集…
spaces-delete-menu = スペースを削除…
spaces-run-recipe = レシピを実行

spaces-new-title = 新規スペース
spaces-create = 作成
spaces-edit-title = スペースを編集
spaces-save = 保存
spaces-cancel = キャンセル
spaces-editor-description = 同じプロファイルのスペースどうしで、ログイン状態（Cookie）・履歴・ブックマークを共有します。
spaces-editor-name = 名前:
spaces-editor-name-placeholder = Work
spaces-editor-key = キー:
spaces-editor-key-note =
    英小文字・数字・-・_ が使えます。
    作業フォルダ（~/.noctis/…）と、外部エージェントの環境変数 NOCTIS_CONNECT_SPACE（プロファイル/スペースのキー）に使います。
spaces-editor-key-taken = このキーはほかのスペースで使われています。
spaces-editor-key-folder-exists = このキーの作業フォルダがすでにあります。
spaces-editor-icon = アイコン:
spaces-editor-color = 色:

spaces-delete-last = 最後のスペースは削除できません
spaces-delete-title = 「{ $name }」を削除しますか？
spaces-delete-description = このスペースのタブを閉じ、実行中のターミナルを終了し、会話とレシピを削除します。プロファイル「{ $profile }」も、Cookie・サイトのデータ・履歴・ブックマークとともに削除します。作業フォルダは残ります。この操作は取り消せません。
spaces-delete-description-keep-data = このスペースのタブを閉じ、実行中のターミナルを終了し、会話とレシピを削除します。Cookie・サイトのデータ・履歴・ブックマークはほかのスペースと共有しているため、削除しません。作業フォルダは残ります。この操作は取り消せません。
spaces-delete = 削除

spaces-icon-person = 人
spaces-icon-briefcase = かばん
spaces-icon-house = 家
spaces-icon-book = 本
spaces-icon-graduationcap = 学校
spaces-icon-hammer = ハンマー
spaces-icon-paintbrush = 筆
spaces-icon-flask = フラスコ
spaces-icon-cart = カート
spaces-icon-airplane = 飛行機
spaces-icon-gamecontroller = ゲーム
spaces-icon-music-note = 音楽
spaces-icon-heart = ハート
spaces-icon-star = 星

spaces-color-blue = 青
spaces-color-purple = 紫
spaces-color-pink = ピンク
spaces-color-red = 赤
spaces-color-orange = オレンジ
spaces-color-yellow = 黄
spaces-color-green = 緑
spaces-color-teal = ティール
spaces-color-gray = グレー
spaces-show-working-folder = 作業フォルダを Finder で表示
spaces-working-folder-failed = 作業フォルダを作成できませんでした
spaces-key-change-failed = キーを変更できませんでした
spaces-key-change-folder-exists = { $path } に既に同じ名前の項目があるため、作業フォルダの名前を変えられませんでした。キーは変更していません。
spaces-key-change-move-failed = 作業フォルダの名前を変えられなかったため、キーは変更していません: { $error }
spaces-key-change-save-failed = 変更を保存できなかったため、作業フォルダを元に戻し、キーは変更していません: { $error }
spaces-key-change-restore-failed = 変更を保存できず、作業フォルダも元に戻せませんでした。作業フォルダは現在 { $path } にあります。（{ $error }）
spaces-space-in-profile = { $space }（{ $profile }）
spaces-profile-label = プロファイル:
spaces-new-profile = 新しいプロファイル
spaces-profile-name-label = プロファイル名:
spaces-profile-key-label = プロファイルのキー:
spaces-profile-name-placeholder = 仕事
spaces-profile-key-note =
    英小文字・数字・-・_ が使えます。
    スペースの作業フォルダをまとめるフォルダ（~/.noctis/…）と、NOCTIS_CONNECT_SPACE の前半に使います。
spaces-profile-key-taken = このキーはほかのプロファイルで使われています。
spaces-profile-key-folder-exists = ~/.noctis にこのキーのフォルダがすでにあります。
spaces-profile-edit-title = プロファイルを編集
spaces-profile-editor-description = このプロファイルのスペース: { $spaces }。ログイン状態（Cookie）・履歴・ブックマークを共有しています。
spaces-edit-profile-menu = プロファイルを編集…
spaces-delete-profile-menu = プロファイルを削除…
spaces-profile-delete-last = 最後のプロファイルは削除できません
spaces-profile-delete-title = プロファイル「{ $name }」を削除しますか？
spaces-profile-delete-description =
    { $count ->
       *[other] スペース { $spaces } を削除します。タブを閉じ、実行中のターミナルを終了し、会話とレシピも削除します。
    }プロファイルの Cookie・サイトのデータ・履歴・ブックマークも削除します。作業フォルダは残ります。この操作は取り消せません。
