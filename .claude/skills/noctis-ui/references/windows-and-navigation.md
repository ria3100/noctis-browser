# ウィンドウ・ツールバー・サイドバー

## 1. ブラウザのウィンドウ

**考え方**: ウィンドウの面積はできるだけ Web ページに渡す。タイトルバーとツールバーは 1 段にまとめ、
ページはツールバーの下まで広げて、スクロールしたら潜らせる。

**noctis の作り**（`window/mod.rs` の `make_browser_window`）
- スタイル: `Titled | Closable | Miniaturizable | Resizable | FullSizeContentView`
- `setTitleVisibility(Hidden)`、`setTitlebarAppearsTransparent(true)`、`setToolbarStyle(UnifiedCompact)`
- ページの上端がツールバーに隠れる分は `webkit::set_obscured_top_inset`
  （`WKWebView::setObscuredContentInsets`）で WebKit に伝える。先頭は隠れず、スクロールすると潜る。
- 初期の大きさは `INITIAL_WIDTH` × `INITIAL_HEIGHT`（1200 × 800）。

**制約**
- 内容をツールバーの下に伸ばすので、自前のビューを上端に置くときは、ツールバーの高さ
  （`contentLayoutRect` との差。`window/mod.rs` で KVO している）を避ける。
- macOS 26 では、ツールバーの項目は Liquid Glass の上に乗る。項目の背景を自前で塗らない。

## 2. ツールバー

**考え方**: よく使う操作だけを置く。どれもメニューバーにもある操作にする。

**noctis の作り**（`window/toolbar.rs`）
- 項目: `ITEM_SIDEBAR`、`ITEM_BACK`、`ITEM_FORWARD`、`ITEM_ADDRESS`（中央、`setCenteredItemIdentifiers`）、
  `ITEM_RELOAD`、`ITEM_MORE`（メニュー）。`setDisplayMode(IconOnly)`。
- macOS 26 では、隣り合う項目（サイドバー・戻る・進む）が自動で 1 つの Glass にまとまる。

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
- 背景は `NSVisualEffectView`（`Popover`、`BehindWindow`、`FollowsWindowActiveState`）。
- 幅は `SIDEBAR_WIDTH`（240pt）、コンパクトは `SIDEBAR_COMPACT_WIDTH`（52pt、アイコンだけ）。
  表示・非表示・コンパクトの切り替えは `SIDEBAR_ANIMATION_DURATION`（0.25 秒）でアニメーションする。
- 行は `TAB_ROW_HEIGHT`（32pt）。選択中の行は `labelColor` を `ADDRESS_BAR_FILL_ALPHA` で薄く塗る。

**AppKit の標準の作り方との違い**
- 標準は `NSSplitViewController` と `NSSplitViewItem::sidebarWithViewController`。macOS 26 では
  サイドバーが内容の上に浮かぶ Glass になり、`setAutomaticallyAdjustsSafeAreaInsets` で内容がその下まで広がる。
- noctis の自前のレイアウトは、この見た目を自動では得られない。標準に寄せるなら、
  `NSSplitViewController` への置き換え（大きな変更）か、`NSGlassEffectView` を背景に使うかを選ぶ
  （[controls-and-materials.md](controls-and-materials.md) §4）。

## 4. 下部ターミナル

- `window/layout.rs`。高さは `TERMINAL_DEFAULT_HEIGHT`（280pt）、最小 `TERMINAL_MIN_HEIGHT`（80pt）、
  ページは最低 `TERMINAL_MIN_PAGE_HEIGHT`（120pt）残す。境目は `DIVIDER_HIT_HEIGHT`（5pt）でつかめる。
- 開閉は `TERMINAL_ANIMATION_DURATION`（0.25 秒）。高さは設定に保存する。

## 5. 補助のウィンドウ・シート・ポップオーバー

| 種類 | 使うとき | noctis の例 |
|---|---|---|
| 補助のウィンドウ | 開いたまま使える一覧や設定 | 設定（`window/settings.rs`）、履歴・ブックマーク（`library.rs`）、ダウンロード（`downloads.rs`） |
| シート | そのウィンドウの操作を止めて確認・入力する | 確認、ファイル選択、サイトデータの消去、接続の情報 |
| ポップオーバー・子ウィンドウ | 部品のすぐそばに一時的に出す | アドレスバーの候補（`suggestions.rs`、子ウィンドウ） |

- 補助のウィンドウは `ui::make_panel_window` で作り、閉じても解放しない（`keep_when_closed`）。
  大きさを覚えるものは `setFrameAutosaveName`、縮めすぎを防ぐものは `setMinSize`。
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
