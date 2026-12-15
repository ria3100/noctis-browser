---
name: noctis-ui
description: noctis の macOS UI（crates/shell-macos の AppKit 部分）を作る・変えるときの指針。ウィンドウ、ツールバー、サイドバー、タブ、メニュー、補助パネル、ボタン、色、SF Symbols、ダークモード、アクセシビリティ設定、Liquid Glass（NSGlassEffectView など macOS 26 の API）を扱うときに使う。Web ページの中身や Rust 一般の書き方には使わない（後者は rust-best-practices）。
---

# noctis の UI

noctis の UI は、Rust から objc2 で AppKit を直接使って作っている。SwiftUI も Swift もない。
この skill は、Apple の HIG の macOS 向けの原則と、noctis で決めている作り方をまとめたもの。

前提:
- 対応 OS は **macOS 15.4 以上**（`scripts/bundle.sh` の `LSMinimumSystemVersion`）。
  ビルドは macOS 26 の SDK で行うので、macOS 26 では標準の部品が自動で Liquid Glass の見た目になる。
- バインディングは objc2-app-kit / objc2-web-kit 0.3.2。新しい API は、使う前に
  `~/.cargo/registry/src/*/objc2-app-kit-0.3.2/src/generated/` と SDK のヘッダー
  （`$(xcrun --show-sdk-path)/System/Library/Frameworks/AppKit.framework/Headers`）で名前と型を確かめる。

## 1. 原則（HIG の macOS 向け）

1. **すべての操作をメニューバーに置く。** ツールバー・右クリックメニュー・ボタンだけにある操作を作らない。
   標準のショートカット（⌘T、⌘W、⌘L、⌘[、⌘]、⌘F、⌘G、⇧⌘G、⌘+、⌘−、⌘0 など）は意味を変えない。
   新しいショートカットは `menu.rs` で既存のものと重ならないか確かめる。
2. **内容が主役。** 操作の部品（ツールバー・サイドバー・検索バー）は控えめにし、Web ページの表示を邪魔しない。
   Liquid Glass は操作の層だけに使い、内容（Web ビュー、一覧の行）には使わない（[references/liquid-glass.md](references/liquid-glass.md)）。
3. **システムの部品と色を使う。** 自前で描く前に、AppKit の標準の部品で済まないか考える。
   色は意味で指定する（`labelColor`、`secondaryLabelColor`、`separatorColor`、`controlAccentColor`、
   `windowBackgroundColor`、`selectedContentBackgroundColor` など）。RGB の直書きはしない。
   ダークモード、アクセントカラー、ウィンドウが非アクティブのときの見た目は、これでシステムに合わせられる。
4. **キーボードだけで使える。** 入力欄の Enter / Esc、Tab での移動、メニューからの操作を確かめる。
5. **ユーザーの設定に従う。** 「透明度を下げる」「視差効果を減らす」「コントラストを上げる」に従う（§4）。

## 2. noctis の作り方

### 部品を作る関数
新しく書く前に、既にある関数を使う。

| 用途 | 関数 |
|---|---|
| ボタン・メニュー項目の target / action | `cocoa::TargetAction::set_target_action` |
| メニュー項目 | `cocoa::menu_item`（メニューバーの項目は `menu.rs` の `item`） |
| 文字のボタン、ラジオボタン | `cocoa::button`、`cocoa::radio_button` |
| SF Symbols の画像、画像だけのボタン | `ui::symbol_image`、`ui::symbol_button`、`ui::secondary_symbol_button` |
| 補助のウィンドウ（設定・履歴・ダウンロード） | `ui::make_panel_window` |
| 上から詰めるスクロールの中身 | `ui::FlippedView` |
| シートの警告 | `WindowController::present_alert_sheet` |

objc2 が unsafe にしている呼び出しで、前提が型だけで成り立つものは `cocoa.rs` に足して安全な関数にする。
前提を呼び出し側が守る必要があるもの（KVO、delegate、非公開 API）は、その場で `// SAFETY:` を付けて書く。

### 寸法と定数
- 寸法・時間・透明度は、使うモジュールの先頭に `const` で置き、doc コメントで意味を書く
  （例: `window/sidebar.rs` の `SIDEBAR_WIDTH`、`window/address_bar.rs` の `ADDRESS_BAR_HEIGHT`）。
  同じ値を別のモジュールで使うなら、`pub(crate)` にして共有する。
- 寸法の目安（いまの値）: サイドバー 240pt（コンパクト 52pt）、タブの行 32pt、アドレスバーの高さ 28pt、
  角の丸み 8〜10pt、ファビコン 16pt。新しい部品はこれと揃える。
- アニメーションは 0.15〜0.25 秒（`SIDEBAR_ANIMATION_DURATION` など）。
- SF Symbols の名前も定数にする（例: `NEW_TAB_SYMBOL`）。名前は SF Symbols アプリで確かめ、
  macOS 15 にもある記号を選ぶ（`symbol_image` は見つからないと None、`symbol_button` は panic する）。

### 文言（日本語）
- UI の言語は日本語。です・ます調は使わず、短い動詞句か名詞にする（「新しいタブ」「履歴を消去…」）。
- 押すとさらに入力や確認を求める項目は、末尾に「…」（三点リーダー 1 文字）を付ける。
- 画像だけのボタンには、必ず `accessibilityDescription`（`symbol_image` の第 2 引数）とツールチップを付ける。
- 確認のシートは、何が起きるかを題名に書き、取り消せない操作はボタン名に動詞を使う（「消去」など）。

### ウィンドウの種類
- 通常のウィンドウとプライベートウィンドウ（`WindowKind`）。プライベートは暗い外観と紫のアドレスバーで
  見分けられるようにしている。新しい部品も `is_private()` を見て、見分けが崩れないか確かめる。
- 補助のウィンドウは閉じても解放しない（`keep_when_closed`）。開き直すときは前面に出す。

## 3. Liquid Glass（macOS 26 以降）

詳細と API の対応は [references/liquid-glass.md](references/liquid-glass.md)。要点だけ書く。

- 標準のツールバー、メニュー、ポップオーバー、シートは、何もしなくても macOS 26 で新しい見た目になる。
  まずは標準の部品に任せ、自前の背景（`NSVisualEffectView` や塗り）がそれを打ち消していないか確かめる。
- 自前で Glass を使うのは、ウィンドウの内容の上に浮かぶ操作の部品だけ（例: ページ内検索のバー）。
  Glass の上に Glass を重ねない。近くに複数置くなら `NSGlassEffectContainerView` でまとめる。
- **macOS 15.4 でも動くこと。** macOS 26 の API は `objc2::available!(macos = 26.0)` で分けて呼び、
  15.x では今までの見た目（`NSVisualEffectView` など）にする。分けずに呼ぶと 15.x でクラスやメソッドがなく落ちる。

## 4. アクセシビリティの設定

`NSWorkspace::sharedWorkspace()` で読み、変わったら
`NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification`（`NSWorkspace` の通知センター）で受けて見直す。

| 設定 | メソッド | すること |
|---|---|---|
| 透明度を下げる | `accessibilityDisplayShouldReduceTransparency` | 半透明の背景を不透明にする（標準の部品は自動） |
| 視差効果を減らす | `accessibilityDisplayShouldReduceMotion` | 移動や拡大のアニメーションをやめるか、短いフェードにする |
| コントラストを上げる | `accessibilityDisplayShouldIncreaseContrast` | 薄い区切り線や淡い塗りを濃くする |
| 色以外でも区別 | `accessibilityDisplayShouldDifferentiateWithoutColor` | 色だけで状態を表さない（記号や文字を添える） |

## 5. 変えたら確かめること

UI を変えたら、ビルドして `.app` を起動し、画面で確かめる（スクリーンショットはウィンドウだけを撮る）。

- [ ] ライト／ダーク、通常／プライベートの 4 通りで、文字が読め、区切りが見える
- [ ] ウィンドウを非アクティブにしたときの見た目が不自然でない
- [ ] サイドバーの表示／非表示／コンパクト、ターミナルの表示／非表示でレイアウトが崩れない
- [ ] ウィンドウを小さくしても部品が重ならない
- [ ] メニューバーから同じ操作ができ、ショートカットが効く
- [ ] 「透明度を下げる」「視差効果を減らす」を入れても使える
- [ ] macOS 26 の API を使ったなら、`available!` で分けてあり、15.x の見た目も用意してある
- [ ] `cargo clippy` の警告が 0 件
