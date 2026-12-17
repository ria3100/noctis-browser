# ウィンドウ・ツールバー・サイドバー

## 1. ブラウザのウィンドウ

**考え方**: ウィンドウの面積はできるだけ Web ページに渡す。タイトルバーとツールバーは 1 段にまとめ、
ページはウィンドウより一回り小さい角丸の板にして、まわりをツールバー・サイドバーと同じぼかしで囲む（Zen と同じ）。

**noctis の作り**（`window/mod.rs` の `make_browser_window`）
- スタイル: `Titled | Closable | Miniaturizable | Resizable | FullSizeContentView`
- `setTitleVisibility(Hidden)`、`setTitlebarAppearsTransparent(true)`、`setToolbarStyle(UnifiedCompact)`
- ページの板（`container`）はツールバーの下に置き、右・下・チャット・ターミナルとの間に `layout::PAGE_MARGIN`（8pt）を空け、
  角を `layout::PAGE_CORNER_RADIUS`（10pt、`ui::round_corners`）で丸める。サイドバーとの間は、サイドバーを隠したときだけ空ける。
  まわりは `frame_backdrop`（`ui::chrome_backdrop`）で埋める。チャットとターミナルも同じ角の丸みの板にし、
  ウィンドウの端・ページとの間に同じ余白を空ける（ターミナルの中の文字は板の内側に 6pt 空ける）。
  新しいタブのページ・リンクの URL・ページ内検索バーは板の中に収める。
- 初期の大きさは `INITIAL_WIDTH` × `INITIAL_HEIGHT`（1200 × 800）。

**制約**
- 内容をツールバーの下に伸ばすので、自前のビューを上端に置くときは、ツールバーの高さ
  （`contentLayoutRect` との差。`window/mod.rs` で KVO している）を避ける。
- macOS 26 では、標準のツールバーの項目は枠付きにすると Liquid Glass の台が付く。noctis は Zen に合わせて
  台を付けず、自前のボタン（§2）を置いている。

## 2. ツールバー

**考え方**: よく使う操作だけを置く。どれもメニューバーにもある操作にする。

**noctis の作り**（`window/toolbar.rs`）
- 項目: `ITEM_NAVIGATION`（左。サイドバー・戻る・進む・再読み込みのボタンを `NSStackView` に並べた 1 項目）、
  `ITEM_ADDRESS`（中央、`setCenteredItemIdentifiers`）、`ITEM_EXTENSIONS`（Web 拡張機能。パズルのボタンと「ツールバーに表示」にした拡張のボタン。拡張が 1 つもなければ項目ごと隠す。`window/extension_toolbar.rs`）、`ITEM_CHAT`（エージェントの開閉。開いているときはアクセントカラー。プライベートウィンドウには置かない）、`ITEM_MORE`（右端。押すとボタンの下にメニューを出す）。
- アドレスバーの入力欄の文字は、ダークのテーマでは白（`ui::appearance_color`。標準の色は灰色に寄る）。Split View の操作の対象でない側のカプセルは `secondaryLabelColor` のまま。
- アドレスバー（`window/address_bar.rs`）の右端には、鍵（パスワードアプリを開く）・リーダーモード・翻訳・広告ブロックの盾・星（ブックマーク）を `NSStackView` で並べる
  （`secondary_symbol_button`。使えないページでは隠し、スタックが詰める）。翻訳は訳している間と訳した後に
  アクセントカラーで塗る。盾は表示中のページのドメインで切り替え、止めているときは `shield.slash`。
  鍵（`key`、`window/passwords.rs`）は、ページに `input[type=password]` があるときだけ出す。欄はクライアントの世界で動く
  スクリプト（`MutationObserver`）が見張り、変わったら `noctisPasswordField` で知らせる。読み込み完了時にも調べる（キャッシュから戻ったとき用）。
  `setDisplayMode(IconOnly)`。
- ボタンは `toolbar_button::ToolbarButton`（29pt 四方、枠なし。カーソルを乗せるとアイコンを中心に角丸の背景を描く）。
  別々の項目にするとツールバーが項目の間に広い余白を入れるので、左のボタンは 1 項目にまとめて間隔を決めている。
- ボタンを置いた項目は AppKit が有効・無効を判断しない。`ButtonToolbarItem` の `validate` が
  ボタンの `identifier`（`ITEM_BACK` など）で `WindowController::toolbar_button_state` に問い合わせる。
  新しいボタンを足すときは、ここに状態を足す。
- 項目に `setBordered(false)` を付ける（付けないと、まとめた全体に Glass の台が付く）。

**AppKit の部品**

| 用途 | AppKit / objc2 |
|---|---|
| まとまった操作（戻る／進む など） | `NSToolbarItemGroup`（`groupWithItemIdentifier_titles_selectionMode_labels_target_action`） |
| 主要な操作を目立たせる（macOS 26） | `NSToolbarItem::setStyle(NSToolbarItemStyle::Prominent)`、`setBackgroundTintColor` |
| 狭いときに隠す順序 | `NSToolbarItem::setVisibilityPriority` |
| 戻る・進むのような移動の項目として扱う | `NSToolbarItem::setNavigational` |
| 検索欄 | `NSSearchToolbarItem`（`setSearchField`） |
| サイドバーの境目に合わせた区切り | `NSTrackingSeparatorToolbarItem`（`NSSplitView` が必要） |

**制約**: noctis はアドレスバーを中央に置く自前の項目にしている。項目を足すときは、
狭いウィンドウでアドレスバーが `ADDRESS_BAR_MIN_WIDTH`（240pt）を割らないか確かめる。

## 3. サイドバー（縦のタブ）

**考え方**: サイドバーはナビゲーションの場所。内容とは素材で分け、選択中の行がはっきり分かるようにする。

**noctis の作り**（`window/sidebar.rs`、`window/layout.rs`）
- `NSSplitView` は使わず、`layout_content` で位置を計算する自前のレイアウト。
- 背景はツールバーと同じ `ui::chrome_backdrop`（`NSVisualEffectView` の `FullScreenUI`、`BehindWindow`、
  `Active` に、ウィンドウの背景色を重ねる）。非アクティブのときも不透明にせず透かし、重ねる濃さは
  アクティブ 40%、非アクティブ 25%（`windowDidBecomeMain:` などで `set_chrome_backdrop_active` を呼んで切り替える。
  ツールバーとページのまわりも同じ）。macOS の標準（非アクティブは不透明）とは逆で、利用者の判断で決めた。
  エージェントのカラム（アクティブ 85%、非アクティブ 75%）とターミナル（95%、90%）も、`set_translucent_backdrop_active` で
  同じく非アクティブのときも透かす。新しいタブのページもエージェントのカラムと同じ濃さで透かす。
- 幅は右端（`SidebarDivider`）のドラッグで `SIDEBAR_MIN_WIDTH`〜`SIDEBAR_MAX_WIDTH`（160〜480pt、既定 240pt）に変わる。
  `SIDEBAR_COMPACT_THRESHOLD`（110pt）より細くすると、コンパクト（`SIDEBAR_COMPACT_WIDTH` 52pt、アイコンだけ）になる。
  幅は NSUserDefaults の `SidebarWidth` に保存する（設定ウィンドウには置かない）。
- サイドバーの下部のウィジェット（`window/sidebar_widgets.rs`）は、タブの一覧の下に見出しのない角丸のカード（塗りは文字色の 6%、角 10pt、
  間 8pt）を縦に並べる。時計のほかは中身があるときだけ出し、コンパクト表示とサイドバーを隠しているときは全部隠す。
  中身は 1 秒ごとのタイマー（全ウィンドウ共通）で確かめ、要約が変わったときだけ行を作り直す。行は全体が押せる透明のボタンで、
  メディアの再生・消音のボタンはその上に置く。並び順と出すかは `SidebarWidgets`（「agents,-media,…」）、
  時計の見た目は `SidebarClock`（JSON）に保存し、設定の「外観」と右クリックのメニューで変える。
  表示・非表示・コンパクトの切り替えは `SIDEBAR_ANIMATION_DURATION`（0.25 秒）でアニメーションする。
- 行は `TAB_ROW_HEIGHT`（32pt）。選択中の行は `labelColor` を、ライトでは `ADDRESS_BAR_FILL_ALPHA`、ダークでは `ACTIVE_ROW_DARK_FILL_ALPHA`（少し白く）で塗る（`ui::label_fill_color` でテーマに追従。Split View のグループの背景も同じ作り）。
  閉じるボタン（× は `TAB_CLOSE_SYMBOL_SIZE` 10pt）は、カーソルが乗った行（`NSTrackingArea` の `InVisibleRect`、`hovered_tab`）だけに出す（`refresh_row_close`）。
  エージェントがタブを操作している・タブの会話で返答している・タブのターミナルの中のプログラムが動いていると報告している
  （OSC 9;4。Claude Code が送る。15 秒途絶えたら止まったとみなす）ときは、カーソルが乗っていなければ閉じるボタンの位置に
  黄色い丸（`window/tab_activity.rs`、直径 7pt、`systemYellowColor`）を出し、不透明度を 1 ↔ 0.25 で 0.8 秒ずつ点滅させる
  （「視差効果を減らす」なら点滅させない）。ピン留めの行は、動いている間はピンの代わりに丸を出す。
  スペースの見出しにも、そのスペースのターミナルが動いている間、たたむ矢印の左に同じ丸を出す（`make_header_busy_dot`、`refresh_space_busy_dots`）。
  コンパクトでは、カーソルが乗った行のファビコンの左上の角に、丸い台（`COMPACT_CLOSE_SIZE` 14pt、`windowBackgroundColor`）の上の × を出す。
- タブはスペースごとにまとめる（`window/spaces.rs`）。全スペースの見出し
  （`SPACE_HEADER_HEIGHT` 28pt。色付きのアイコン・名前・矢印・「＋」）を並べ、その下にそのスペースのタブを置く。
  見出しを押すとたたむ。末尾に「スペースを追加」。プライベートウィンドウには見出しを出さない。
  見出しのアイコンはタブの行のファビコンと同じ位置（左から 10pt、`FAVICON_SIZE`）にそろえ、コンパクトでも中央に来るようにする。
- `tabs` と `tab_rows` は同じ順で、スペースの順にそろえる（`sort_tabs_by_space`）。スペースの中は
  ピン留め → フォルダ（フォルダの順）→ そのほか。
  一覧の並べ替えは `arrange_tab_list` にまとめ、行を直接 `insertArrangedSubview` しない。
- ピン留めとフォルダ（`window/tab_groups.rs`）: ピン留めの行は閉じるボタンの代わりに `pin.fill`。
  フォルダの見出しは `FOLDER_HEADER_HEIGHT`（28pt。フォルダのアイコン・名前・矢印）で、中のタブは
  `FOLDER_INDENT`（14pt）字下げする（コンパクトでは字下げしない）。フォルダの一覧は NSUserDefaults の `TabFolders.<スペース>`。
  ドラッグ（`window/tab_drag.rs`）では、写しの中心にいちばん近い先（`DropTarget`: タブの行・フォルダの見出し・一覧の末尾）へ動かし、
  行ならその行と同じフォルダ、見出しならそのフォルダの先頭、末尾ならフォルダの外に入れる（ピン留めはピン留めの中だけで並べ替える）。
- スリープ（`window/tab_sleep.rs`）: 読み込んでいないタブ（`pending`）も、題名はほかのタブと同じ濃さで出す。
- 同じサイトのまとめ（`window/site_stacks.rs`）: ピン留めとフォルダの外のタブを、ホスト名ごとに 3 つ以上（一度まとめたら 2 つまで）で
  まとめる。見出しはフォルダの見出しと同じ `FolderHeaderView` と高さで、ファビコン・名前・件数・矢印。中のタブは `FOLDER_INDENT` 字下げし、
  題名から見出しの名前を省く。たたんでいるかはウィンドウごとで保存しない。設定は NSUserDefaults の `TabStacks`（既定は入）と `TabStacksNever`。
- タブの行の右クリック（`tab_context_menu`、`window/split.rs`）: Split View、ピン留め、フォルダ、スリープ、閉じる。
- Split View（`window/split.rs`）: 始めると表示中のタブの右に新しいタブを開いて組にする（新しいタブのページは右の側だけに重ねる）。
  タブの Web ビューは、タブごとの入れ物（`tabs.rs` の `tab_host`）に入れて板に置き、Split View では入れ物を板の左右の半分に置く
  （Web インスペクタは Web ビューの親の大きさに合わせて置かれるため。見せる・隠す・角の丸みも入れ物に付ける）。
  リーダーモード（`window/reader.rs`、中身は `reader/mod.rs`）の表示（`ReaderWebView`）も、この入れ物のページの上に重ねる
  （JavaScript を切った WKWebView。リンクと「保存」「閉じる」は `decidePolicyForNavigationAction` で受け取る）。
  サイドバーでは右のタブを左のタブのすぐ下に並べ（`spaces.rs` の `split_ordered`。左が上、右が下）、2 行の後ろに
  背景と枠を 1 枚敷いてひとつのグループに見せる（`split_sidebar.rs` の `refresh_split_group`。一覧の並びには入れない
  `NSBox` を行より奥に置き、制約で 2 行に合わせる）。見出しや字下げはなく、たたまない。
  片方の行をもう一方の行へドラッグすると左右を入れ替える（`tab_drag.rs` の `swap_split_by_drag`）。
  組の外（ほかの行・フォルダの見出し・一覧の末尾）へドラッグすると、Split View をやめてそこへ移す（`move_dragged_tab`）。
  ほかのタブの行の真ん中（中心から `TAB_MERGE_ZONE` の内）に重ねて離すと、そのタブ（左）とドラッグしたタブ（右）で組む。
  重ねている間は行をアクセントカラーで縁取り（`mark_merge_target`）、ほかの行は写しの中心が行の真ん中を越えてから詰める。たたんだフォルダの中の組のタブに
  切り替えるとフォルダを開く（`reveal_tab_group`）。Split View をやめるのは行の右クリック。ツールバーのアドレスバーは入れ物（`split_address.rs` の `AddressHolder`）の中で
  左右に分け（左右のページを 50:50 とみなし、それぞれのページの真上に置く。ツールバーの左右のボタンに重なるときは中央を保って縮める）、
  操作の対象の側に本物のアドレスバー、もう一方に URL だけのカプセル（`PeerAddress`。押すとそちらに切り替え）を置く。
  ツールバーの項目の枠の外はクリックが届かないので、Split View の間は 2 つのカプセルをタイトルバーのビュー（閉じるボタンの親）に移し、
  縦は閉じるボタンにそろえる。各カプセルのすぐ左に、そのページの戻る・進む・再読み込み（`PaneButtons`、アクション `splitPaneNavigation:`、
  tag で左右と操作を表す）を置き、ボタンとカプセルを合わせた幅をページの中央にそろえる。ツールバーの左の戻る・進む・再読み込みは隠す（サイドバーのボタンは残す）。板を `SPLIT_GAP`（8pt）で分け、それぞれの Web ビューの角を丸める。
  表示中のほうを示す縁取りは出さない（操作の対象は、アドレスバーの入力欄の側で分かる）。
  境目は板の上に置いた `SplitDivider`（つかめる幅 `DIVIDER_GRAB_WIDTH`、カーソルは左右の矢印）で、ドラッグで左の割合を変える。
  片側は `MIN_PANE_WIDTH`（200pt）以上、中央から `SNAP_DISTANCE`（20pt）以内なら 50:50 に吸い付く。
  ダブルクリックで 50:50 に戻す。割合はセッションに保存する。
- コマンドパレット（`window/palette.rs`、⌘K）: ウィンドウの上寄りに浮かべる枠なしのパネル（`Menu` 素材、角 14pt）。

**AppKit の標準の作り方との違い**
- 標準は `NSSplitViewController` と `NSSplitViewItem::sidebarWithViewController`。macOS 26 では
  サイドバーが内容の上に浮かぶ Glass になり、`setAutomaticallyAdjustsSafeAreaInsets` で内容がその下まで広がる。
- noctis の自前のレイアウトは、この見た目を自動では得られない。標準に寄せるなら、
  `NSSplitViewController` への置き換え（大きな変更）か、`NSGlassEffectView` を背景に使うかを選ぶ
  （[controls-and-materials.md](controls-and-materials.md) §4）。

## 4. 下部ターミナル

- ターミナルとエージェントのカラムは、タブごとに持つ。開閉の状態・シェル（`Tab::terminal`）・会話（`Tab::chat_session`、
  セッションの保存用の ID）をタブが持ち、タブを切り替える・Split View の組が変わると `sync_tab_panels` が
  そのタブのとおりにする。Split View のときは左のタブのもの（`panel_tab`）を出す。枠（`terminal_panel`）は
  ウィンドウに 1 つで、タブごとの `TerminalView` を入れて、表示中のタブのもの以外は隠す。
  タブを閉じるとシェルを終了し（`discard_tab_terminal`）、会話は残す（チャットの会話の一覧から開き直せる）。
  開閉と会話はタブとともに保存し（session の `chat`・`terminal`・`chatSession`）、次の起動で同じタブに戻す。
- タブのターミナルも、シェルはそのタブのスペースの作業フォルダで起動し、noctis につなぐ鍵の環境変数を渡す（`prepare_tab_terminal`。プライベートウィンドウはホームで、鍵も渡さない）。
- ターミナルのコマンドが終わったときの通知は `window/terminal_notify.rs`（libghostty の COMMAND_FINISHED を受ける。押したときは `open_notified_terminal`）。
- 「ファイル」>「ほかのブラウザから取り込む…」のシートは `window/browser_import.rs`（読み込みは `noctis_storage::import`）。
- スペースのターミナル（`window/space_terminal.rs`）: スペースごとに「+」でいくつでも持ち、`~/noctis/<スペース名を小文字のスネークケースにしたもの>`（`folder_name`。一時プロファイルでは一時フォルダの下）で起動する。
  枠の上端に帯（`window/terminal_strip.rs`、`STRIP_HEIGHT` 24pt の `NSStackView`）を置き、「Page」（表示中のタブのターミナル。
  ファビコン）・スペースのターミナル（スペースのアイコンと色、「Personal 1」など）・「+」（`secondary_symbol_button`）を並べる
  （`refresh_terminal_strip`）。項目（`StripItem`、`NSBox` の子クラス）はサイドバーのタブの行と同じ見た目で、角丸 8pt、
  選んでいるものだけ `ACTIVE_ROW_DARK_FILL_ALPHA` で塗り、スペースのターミナルはカーソルが乗ったときだけ 10pt の × を出す。
  動いている項目には × の位置に黄色い丸（`refresh_strip_busy`）。右クリックでも閉じられる。
  選んでいる間は `SpaceTerminals::open` で、同じスペースのタブに切り替えても枠を開いたままにする（`shown_space_terminal`）。
  枠を閉じると open だけ戻し、開き直すと選んでいたものを出す。プライベートウィンドウは帯を作らない。
  作業フォルダには `AGENTS.md`・`CLAUDE.md`・`.mcp.json`・`.claude/settings.json`（`enabledMcpjsonServers`）・`.agents/plugins/noctis/`（agy のフォルダのプラグイン。環境変数をそのまま受け継ぐので `/bin/sh -c` で中継を起動）の雛形を置き（`write_templates`、ないものだけ。スペースのターミナルを出すたび `space_terminal_presented` と、起動時に既にある作業フォルダへ `fill_space_folders`）、シェルには
  `agent::space_terminal_environment` の環境変数（ソケット・鍵・中継のパス）を渡す（`TerminalView::set_environment`）。
  新しいタブ（復元でないタブ）は、設定「タブ > 新しいタブ」（NSUserDefaults の `NewTabOpensTerminal`・`NewTabOpensAgent`、既定は切）が
  入ならターミナル・カラムを開いた状態で作る（`insert_tab`。カラムはプライベートウィンドウでは開かない）。
- `window/layout.rs`。高さは `TERMINAL_DEFAULT_HEIGHT`（280pt）、最小 `TERMINAL_MIN_HEIGHT`（80pt）、
  ページは最低 `TERMINAL_MIN_PAGE_HEIGHT`（120pt）残す。境目は `DIVIDER_HIT_HEIGHT`（5pt）でつかめる。
- 開閉は `TERMINAL_ANIMATION_DURATION`（0.25 秒）。高さは設定に保存する。
- 背面はエージェントのカラムと同じぼかしで、透ける割合はアクティブのとき 5%、非アクティブのとき 10%
  （`terminal.rs` の `BACKDROP_ACTIVE_TINT_ALPHA`・`BACKDROP_INACTIVE_TINT_ALPHA`）。
  ターミナルの配色は Ghostty の設定のもので暗い背景が前提なので、背面はテーマによらずダークの見た目にする。
  noctis の中だけ Ghostty の `background-opacity` を 0 に上書きして、この背面を見せる（ユーザーの設定ファイルは変えない）。

## 5. エージェントのカラム（右側）

- `window/chat_column.rs`（カラムの開閉・幅・境目）と `chat/mod.rs`（中身の `ChatPanel`）。
  「表示 > エージェント」（⌃⌘A、`toggleChat:`）で開閉し、プライベートウィンドウでは使えない。
- 幅は左端（`ChatDivider`）のドラッグで `CHAT_MIN_WIDTH`〜`CHAT_MAX_WIDTH`（280〜640pt、既定 360pt）。
  NSUserDefaults の `ChatWidth` に保存する。開閉は 0.25 秒で右から出入りする。
  下部ターミナルはカラムの下まで全幅に広げ、カラムはターミナルの上に置く。ページ内検索バーはカラムの幅を除いた範囲に置く
  （`layout.rs` の `chat_width`）。
- 構成は上から、見出し（`HEADER_HEIGHT` 36pt）、区切り、会話の表示、入力欄（`INPUT_HEIGHT` 72pt）。
  背景はサイドバーと同じ `ui::chrome_backdrop`。
- 見出しは左にセッションの `NSPopUpButton`（長い題名は縮めて省略）、右端に「新しいエージェント」と「…」。
  右端のボタンはツールバーと同じ `ToolbarButton` と `toolbar_symbol`（カーソルを乗せると背景が出る）。
- セッションの選択は、全スペースのセッションをスペースの見出しごとに並べる。
- 会話の表示は WKWebView（`chat/chat.html`。保存しないデータストア、CSP で外部の読み込みを禁止、背景は透かす）。
  Markdown は HTML をエスケープしてから書式を付け、リンクは http(s) だけにする。
  リンクはセッションのスペースの新しいタブで開く。確認のカードの答えは `noctis-approval:` のリンクで受け取る。
  会話が空のときは、案内の文の下によく使う依頼のボタン（丸い枠の `a.prompt`）と歯車（`a.settings`）を縦に並べ、
  `noctis-prompt:<番号|settings>` のリンクで受け取る（`agent_prompts.rs` が NSUserDefaults の `AgentQuickPrompts` に保存、
  設定の「エージェント」の一覧と編集のシートは `window/agent_prompt_settings.rs`）。外部のエージェントでは出さない。
- エージェント・レシピ（`agent_recipes.rs` が NSUserDefaults の `AgentRecipes` に保存、実行と定期実行は `window/recipes.rs`、
  設定の「エージェント」の「レシピ」の一覧と編集のシート・変数を尋ねるシートは `window/recipe_settings.rs`）。
  実行する入口は「表示」>「レシピを実行」（`menu.rs` の `RECIPES_MENU`、レシピを変えたら `recipes_changed` で並べ直す。
  コマンドパレットはメニューバーから項目を集めるので、ここにも出る）と、サイドバーのスペースの見出しの右クリックの
  「レシピを実行」（そのスペースのものだけ）。エージェントのカラムの「…」に「この会話をレシピにする…」を置く。
- 設定の「エージェント」の「外部のエージェント」（`window/agent_client_settings.rs`）。Claude Code・Codex・Cursor・Gemini CLI の
  行に「登録」／「登録を解除」／「登録し直す」（別の場所の noctis が登録されているとき）を置き、その下に承認したプログラムの行
  （名前（スペース）・パス・「取り消す」）を並べる。設定の書き込みは `agent/client_config.rs`。
  初めてつないできたプログラムには、アプリの前面に出して NSAlert のモーダル（つなぐスペースのポップアップつき）で承認を尋ねる
  （`agent/clients.rs`。NSUserDefaults の `AgentClients` に保存）。
  決めた時刻の実行は 5 秒ごとのタイマーで確かめ、終わったら `notifications::notify_agent` で通知する（押すと会話を開く）。
  文字色・背景は `prefers-color-scheme` の CSS 変数で、ライトとダークを作り分ける。
- 入力欄は AppKit の `NSTextView`（Enter で送信、Shift+Enter で改行）。背景は `labelColor` を
  `INPUT_FILL_ALPHA`（0.06）で塗り、`INPUT_BORDER_ALPHA`（0.14）の枠線を付けた `NSBox`（Custom、角の丸み 12pt）。
  外側の余白は会話の左右の余白にそろえた `INPUT_MARGIN`（12pt）。プレースホルダーは入力した文字と同じ位置に置く。
  送信ボタンは右下で、入力があるときと停止のときだけアクセントカラーにする。Writing Tools は右クリックのメニューからだけ使う。
- エージェントが操作中のタブは隠さずに、表示中のタブの下に重ねる（`set_agent_operating`）。
  タブを `setHidden` で隠すと WebKit が処理を絞るため。
- 入力欄の下の行（`INPUT_BOTTOM_ROW_HEIGHT` 34pt）に、左からタブを添付するボタン（`paperclip`）、
  添付したタブ（`NSStackView` に並べた小さなボタン。押すと外す）、右端に送信ボタンを置く。
  添付できるのはセッションのスペースのタブだけ。送った発言には、添付したタブの題名を小さく添えて表示する。
- 「このページを AI で要約」「このページについて AI に質問」は「表示」メニューと、ページの右クリックの
  メニュー（`PageWebView` の `willOpenMenu:withEvent:`）に置く。文章を選んでいれば「選択した部分を AI に説明してもらう」も出す。
  プライベートウィンドウでは出さない・使えない。
- 「…」のメニューの「ブラウザの操作を Haiku に任せる」（Claude Code だけ、印の付く切り替え）は、会話は選んだモデルのまま、
  ページの操作を Haiku のサブエージェントに任せる。任せた呼び出しはチャットに「Haiku に操作を任せる」と出る。
- 外部のエージェント（新しいエージェント >「外部のエージェントから接続…」）では、入力欄に送れないことを
  プレースホルダーで示し、送信と添付のボタンを隠す。接続の設定は「…」のメニューからコピーする。
- 確認のカードに理由がある（購入・削除などの言葉のボタン、パスワードやカード情報）ときは、
  「今回だけ許可」で、その 1 回だけを許可する（サイトの許可として記録しない）。

### レスポンシブデザインモード（`window/responsive.rs`）

- 「開発」メニューとツールバーの「…」から、表示中のタブで入る・出る（⌥⌘R）。状態はタブごと。
- ページの板の上端に端末を選ぶバー（端末・幅 × 高さ・縦横・画面の倍率・iPhone の User Agent・終了）を出し、
  Web ビューを端末の大きさにして中央に置く。板より大きい端末は `_setViewScale:` で縮めて見せ、
  縮めた分は `_setOverrideDeviceScaleFactor:` で devicePixelRatio を戻す（どちらも非公開 API）。

### リンクのプレビュー（`window/peek.rs`）
- ページの領域に暗い膜（`PeekOverlay`、`DIM_ALPHA`）を重ね、`CARD_INSET`（36pt）内側に角丸の板を置く。
  板の上に `HEADER_HEIGHT`（40pt、`HeaderView` 素材）の帯（URL・「タブで開く」・閉じる）。閉じるボタンは Esc。

### その場の解説（`window/inline_explain.rs`）
- `NSPopover`（Transient）を選んだ部分の下に出す。中身は `Popover` 素材の背景に、文章・スピナー・「エージェントで続ける」。
  幅 `POPOVER_WIDTH`（360pt）。答えは Apple Intelligence（`assistant.rs`、`swift/Assistant.swift`）。

### 新しいタブのページ（`window/new_tab_page.rs`）

- 何も読み込んでいないタブ（URL がない・about:blank、読み込み中でない、復元待ちでない）の上に重ねる。
  Web ページではなく AppKit の部品で作る（ページのスクリプトから触れられないように）。
- 背景はチャットのカラムと同じ `ui::chrome_backdrop` で、アクティブかどうかの濃さも `set_work_area_backdrop_active` でそろえる。
- 中央に検索の入力欄（カプセル形、高さ 46pt、最大幅 560pt。`noctis_core::resolve_location` で URL か検索かを決める）、
  その下にスペースのショートカット（`shortcuts.rs`。最大 10 件、5 列）をアイコンと題名で並べる。
  ショートカットは右クリックで編集・削除し、最後の「ショートカットを追加」で足す。アイコンはサイトの
  apple-touch-icon か favicon.ico を Cookie を残さないセッションで取り、取れなければ地球のマークにする。
- プライベートウィンドウでは検索の入力欄だけを出す。

## 6. 補助のウィンドウ・シート・ポップオーバー

| 種類 | 使うとき | noctis の例 |
|---|---|---|
| 補助のウィンドウ | 開いたまま使える一覧 | 履歴・ブックマーク（`library.rs`）、ダウンロード（`downloads.rs`） |
| シート | そのウィンドウの操作を止めて確認・入力する | 確認、ファイル選択、サイトデータの消去、接続の情報 |
| ポップオーバー・子ウィンドウ | 部品のすぐそばに一時的に出す | アドレスバーの候補（`suggestions.rs`、子ウィンドウ） |

- 補助のウィンドウは `ui::make_panel_window` で作り、閉じても解放しない（`keep_when_closed`）。
  大きさを覚えるものは `setFrameAutosaveName`、縮めすぎを防ぐものは `setMinSize`。
- 設定（`window/settings_window.rs`）は補助のウィンドウにせず、本体のウィンドウの中身のツールバーの下に
  `SettingsOverlay` を重ねて出す（ツールバーは残す）。左はサイドバーと同じ幅・同じ背面の分類の列（右上に × 、
  題名「設定」、選んだ行はサイドバーの表示中のタブと同じ塗り）、右はページの板と同じ角丸の板。Esc と、別のタブへの切り替え（`activate_tab`）でも閉じる。
  開いている間はアドレスバーに `noctis://settings/<分類>` を出し、鍵・リーダーモード・翻訳・広告ブロック・星を隠す。
  アドレスバーに設定の URL を入れると開き（`parse_settings_url`）、ほかの URL を入れると閉じてそのページを開く。
  設定のシートやパネル（消去の確認、拡張のファイル選択）は本体のウィンドウに出す（`settings_window()`）。
  設定は見出しの下の角丸の枠（`CARD_*`、右の板の幅いっぱい。最小 480pt。幅が変わると説明の折り返し幅を直す）にまとめ、1 行ずつ名前と説明を左、操作を右に置く。
  入れる・切るは `NSSwitch`、選ぶものはポップアップ、消去などはボタン。
  「サイトの許可」は表なので、枠ではなく `site_permissions_window::make_page` の一覧を板にそのまま置く。
  設定を足すときは `settings_sections` に行を足す（値の読み書きは `window/settings.rs`）。
  「拡張機能」の画面は `window/extension_settings.rs`。拡張ごとのスイッチとボタンは、どの拡張の何かを identifier に入れる。
- アプリ全体を止めるモーダル（`runModal`）は避け、シートにする（例外は libghostty のコールバックの中など、シートにできない場合）。

## HIG

[Windows](https://developer.apple.com/design/human-interface-guidelines/windows)、
[Toolbars](https://developer.apple.com/design/human-interface-guidelines/toolbars)、
[Sidebars](https://developer.apple.com/design/human-interface-guidelines/sidebars)、
[Split views](https://developer.apple.com/design/human-interface-guidelines/split-views)、
[Sheets](https://developer.apple.com/design/human-interface-guidelines/sheets)、
[Panels](https://developer.apple.com/design/human-interface-guidelines/panels)、
[Popovers](https://developer.apple.com/design/human-interface-guidelines/popovers)、
[Alerts](https://developer.apple.com/design/human-interface-guidelines/alerts)
