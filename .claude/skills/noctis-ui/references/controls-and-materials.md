# 部品・色・文字・素材

API 名は macOS 26.5 SDK のヘッダーと objc2-app-kit 0.3.2 の生成コードで確かめたもの。
SDK や objc2 を上げたら確かめ直す。

## 1. ボタン

**考え方**: 操作の重さに合わせて見た目を選ぶ。ツールバーやサイドバーの中は枠のない記号のボタン、
シートやパネルの決定は文字のボタン。1 つの画面で強調するボタンは 1 つにする。

| 用途 | AppKit / objc2 | noctis の関数 |
|---|---|---|
| 記号だけ、枠なし | `NSButton::buttonWithImage_target_action` + `setBordered(false)` | `ui::symbol_button`、`ui::secondary_symbol_button`（控えめな色） |
| 文字のボタン | `NSButton::buttonWithTitle_target_action` | `cocoa::button` |
| ラジオボタン | `NSButton::radioButtonWithTitle_target_action`（同じ親・同じ action が 1 組になる） | （いまは使っていない。選ぶものはポップアップにする） |
| Glass のボタン（macOS 26） | `NSButton::setBezelStyle(NSBezelStyle::Glass)` | なし |
| ボタンの形（macOS 26） | `NSButton::setBorderShape(NSControlBorderShape::Capsule など)` | なし |
| 既定のボタン（Enter で押される） | `setKeyEquivalent("\r")` | なし |

- 押せない状態は `setEnabled(false)` にする。押せない理由が分かりにくいときはツールチップで補う。
- 記号のボタンは押せる範囲が狭くなりやすい。並べるときは間隔を空け、つかみやすい大きさを保つ。

## 2. メニュー

**考え方**: メニューバーがすべての操作の一覧。右クリックメニューはその場の対象に効く操作だけを短く並べる。

- メニューバー: `menu.rs`（`build_main_menu`）。ショートカットは既存のものと重ならないか確かめる
  （⌘T、⌘N、⌘W、⌘L、⌘R、⌘[、⌘]、⌘F、⌘G、⇧⌘G、⌘+、⌘−、⌘0 などが使用中）。
- 右クリックメニュー: Web ページは WebKit のメニューを `window/context_menu.rs` で作り替える。一覧は `library.rs`。
- まだない機能の項目は、action を None にして押せない表示にする（`toolbar.rs` の「…」メニュー）。
- 項目に記号を付けるときは `NSMenuItem::setImage(symbol_image(...))`。付けるならその組の項目すべてに付ける。

## 3. 入力欄

| 用途 | AppKit | noctis の例 |
|---|---|---|
| 1 行の入力 | `NSTextField` | アドレスバー（`window/address_bar.rs`） |
| 検索 | `NSSearchField`（`setSendsSearchStringImmediately`） | ページ内検索（`find_bar.rs`）、一覧の検索（`library.rs`） |

- Enter で確定、Esc で取り消し（または閉じる）。入力中の候補は `controlTextDidChange:` で受ける。
- 欄を前面にしたら文字を全選択する（`cocoa::select_all_text`）。上書きしやすくするため。
- 件数などの補助の表示は `secondaryLabelColor`。いちばん長い文言が収まる幅にする。狭い欄の短い状態の表示は英語でよい（`find_bar::NOT_FOUND_LABEL`）。

## 4. 素材と Liquid Glass

**考え方**
- **Liquid Glass は操作の層だけに使う。** ツールバー、サイドバー、浮かぶ検索バーやボタンの群れなど。
  内容（Web ビュー、一覧の行、設定の本文）には使わない。
- **重ねない。** Glass の上に Glass を置かない。Glass の中身は文字・記号・普通の部品にする。
- **色は控えめに。** `tintColor` は主要な操作 1 つを目立たせるときだけ。プライベートウィンドウの紫のように
  状態を示す色は、今のやり方（アドレスバーの板を紫で塗る）を保つ。
- **標準の部品を先に使う。** ツールバー、メニュー、ポップオーバー、シートは自動で新しい見た目になる。
  自前の Glass は、標準の部品でできないときだけ使う。
- 「透明度を下げる」が入っていると、標準の Glass は自動で不透明になる。自前の半透明の塗りは自分で対応する
  （[accessibility.md](accessibility.md)）。

**API**

| 用途 | objc2（`objc2_app_kit`） | 対応 OS |
|---|---|---|
| 中身を Glass に入れるビュー | `NSGlassEffectView`（`setContentView`、`setCornerRadius`、`setTintColor`、`setStyle`） | 26.0 |
| Glass の種類 | `NSGlassEffectViewStyle::Regular` / `Clear` | 26.0 |
| 近くの Glass をまとめる | `NSGlassEffectContainerView`（`setContentView`、`setSpacing`） | 26.0 |
| 内容をタイトルバーやサイドバーの下まで伸ばす | `NSBackgroundExtensionView`（`setContentView`、`setAutomaticallyPlacesContentView`） | 26.0 |
| 小さめの部品の寸法 | `NSView::setPrefersCompactControlSizeMetrics` | 26.0 |
| 特大の部品 | `NSControlSize::ExtraLarge` | 26.0 |
| スクロール端のぼかし | `NSScrollEdgeEffectStyle`、`preferredScrollEdgeEffectStyle`。objc2-app-kit 0.3.2 には**ない** | 26.1 |
| 従来の半透明の素材 | `NSVisualEffectView`（`setMaterial`、`setBlendingMode`、`setState`） | — |

- `NSColor::colorWithAlphaComponent` などで作った色は、その時点の描画の外観で決まった固定の色になる
  （テーマを切り替えても変わらない）。テーマに合わせたい色は、ビューの `effectiveAppearance()` の
  `performAsCurrentDrawingAppearance` の中で作り、テーマが変わったら作り直す（`ui::set_chrome_backdrop_active`）。
- Glass は後ろのページの明るさに合わせて明るく・暗くなる。白いページの上では、ダークテーマでも白い Glass になる。
  ダークテーマで黒いままにしたいときは `ui::FloatingGlass` を使う（後ろに暗い下地を敷き、黒を 40% 重ねる。
  `tintColor` だけでは中の文字が暗い色のままで、灰色にしかならない）。
- `NSGlassEffectView` で Glass に入ると保証されるのは `contentView` だけ。ほかに `addSubview` したビューの
  重なり順は保証されない。中身は 1 つのビューにまとめて `contentView` に入れる。
- `NSGlassEffectContainerView` の `spacing` は既定 0。0 でも描画はまとめられ、形は融合しない。
  近づいたら形を融合させたいときだけ値を大きくする。
- 26.1 以降の API は `objc2::available!(macos = 26.1)` で分ける。objc2-app-kit にないメソッドは
  `webkit::responds_to` で確かめてから `msg_send!` で呼ぶ。

**noctis でいま自前の背景を使っているところ**（macOS 26 の見た目に合わせるときに見直す候補）

| 場所 | 今の作り | 方向 |
|---|---|---|
| `window/mod.rs` ツールバーの背景 | `ui::chrome_backdrop`（`FullScreenUI` に背景色を重ねる。Zen の透け具合に合わせた） | — |
| `window/sidebar.rs` サイドバー | 同上 | — |
| `window/toolbar_button.rs` ツールバーのボタン | 枠なしの `NSButton` に、ホバーの角丸の背景を自前で描く（Glass の台は付けない） | — |
| `window/address_bar.rs` アドレスバー | Glass は使わない。`NSBox`（`style_address_plate`。角丸、サイドバーの表示中のタブの行と同じ塗り。プライベートは紫）。Split View のもう一方のカプセル（`PeerAddress`）も同じ | — |
| `find_bar.rs` ページ内検索のバー | `ui::FloatingGlass`（`Regular`、カプセル形） | — |
| `link_status.rs` リンクの URL（ページの左下） | `ui::FloatingGlass`（`Regular`、カプセル形、高さ 26pt）。非公開のデリゲート `_webView:mouseDidMoveOverElement:withFlags:userInfo:` で受ける | — |
| `suggestions.rs` アドレスバーの候補 | 子ウィンドウに `NSVisualEffectView`（`Menu`）、角の丸み 10pt | 同上 |

## 5. 色

- 意味で指定する。RGB を直書きしない。

| 用途 | `NSColor` |
|---|---|
| 本文・主な記号 | `labelColor` |
| 補助の文字・控えめな記号 | `secondaryLabelColor`（さらに弱く `tertiaryLabelColor`） |
| 区切り線・枠 | `separatorColor` |
| 選択中（強調） | `selectedContentBackgroundColor`、`controlAccentColor` |
| 背景 | `windowBackgroundColor`、`controlBackgroundColor` |
| 状態の色 | `systemPurpleColor`（プライベート）、`systemYellowColor`（ブックマーク済み）など `system*Color` |

- 薄い塗りは `labelColor().colorWithAlphaComponent(...)` で作る（ライト／ダークの両方で効く）。
  透明度は定数にする（`ADDRESS_BAR_FILL_ALPHA` など）。
- 色だけで状態を表さない。記号や文字を添える。

## 6. 文字

- システムフォント（`NSFont::systemFontOfSize`、`NSFont::systemFontSize()`）を使い、大きさは標準の値から選ぶ。
  補助の文字は小さくするより色で弱める。
- 等幅が必要なのはターミナルだけ（libghostty が描く）。
- 切れる可能性がある文字は `setLineBreakMode(TruncatingTail)` とツールチップで全文を見られるようにする。

## 7. SF Symbols

- 名前は定数にする（例: `NEW_TAB_SYMBOL`）。SF Symbols アプリで名前を確かめる。
- `symbol_image` は見つからないと None、`symbol_button` は panic する。
- 同じ意味には同じ記号を使う（新しいタブ、ブックマーク、閉じる など）。塗り（`.fill`）は選択中・オンの状態に使う。
- 必ず説明（`accessibilityDescription`）を付ける。

## HIG

[Buttons](https://developer.apple.com/design/human-interface-guidelines/buttons)、
[The menu bar](https://developer.apple.com/design/human-interface-guidelines/the-menu-bar)、
[Menus](https://developer.apple.com/design/human-interface-guidelines/menus)、
[Context menus](https://developer.apple.com/design/human-interface-guidelines/context-menus)、
[Text fields](https://developer.apple.com/design/human-interface-guidelines/text-fields)、
[Search fields](https://developer.apple.com/design/human-interface-guidelines/search-fields)、
[Materials](https://developer.apple.com/design/human-interface-guidelines/materials)（Liquid Glass を含む）、
[Color](https://developer.apple.com/design/human-interface-guidelines/color)、
[Dark Mode](https://developer.apple.com/design/human-interface-guidelines/dark-mode)、
[Typography](https://developer.apple.com/design/human-interface-guidelines/typography)、
[SF Symbols](https://developer.apple.com/design/human-interface-guidelines/sf-symbols)
