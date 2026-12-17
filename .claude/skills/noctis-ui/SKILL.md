---
name: noctis-ui
description: noctis の macOS UI（crates/shell-macos の AppKit 部分）を新しく設計する・変える・レビューするときの指針。ウィンドウ、ツールバー、サイドバー、タブ、メニュー、補助パネル、ボタン・入力部品、色、SF Symbols、Liquid Glass、キーボード操作・VoiceOver を扱う作業で使う。見た目や操作が変わらない Rust の実装・ロジックの変更、Web ページの中身には使わない。
---

# noctis の UI

noctis の UI は、Rust から objc2 で AppKit を直接使って作っている（SwiftUI も Swift もない）。
この skill は、Apple の HIG の考え方を noctis 向けに自分の言葉でまとめ、AppKit での作り方と
noctis の決まりを添えたもの。HIG の本文は写さず、根拠はリンクで示す。

## 前提

- **対応 OS は macOS 26 以上**（`flake.nix` の `darwinMinVersionHook`、`scripts/bundle.sh` の
  `LSMinimumSystemVersion`）。macOS 26 の SDK でビルドするので、標準の部品は自動で Liquid Glass の見た目になる。
  26.0 の API は OS を確かめずに使ってよい。**26 より前の見た目や API の情報（HIG の旧版、古い記事）を混ぜない。**
- バインディングは objc2-app-kit / objc2-web-kit 0.3.2。API を使う前に、名前と型を
  `~/.cargo/registry/src/*/objc2-app-kit-0.3.2/src/generated/` と SDK のヘッダー
  （`$(xcrun --show-sdk-path)/System/Library/Frameworks/AppKit.framework/Headers`）で確かめる。

## 使い方

| 作業 | 読むもの |
|---|---|
| ウィンドウ、ツールバー、サイドバー、エージェントのカラム、分割、補助ウィンドウ、シート | [references/windows-and-navigation.md](references/windows-and-navigation.md) |
| ボタン、メニュー、入力欄、色、文字、SF Symbols、素材、Liquid Glass | [references/controls-and-materials.md](references/controls-and-materials.md) |
| キーボード操作、VoiceOver、アクセシビリティの設定、アニメーション | [references/accessibility.md](references/accessibility.md) |
| UI のレビュー | 下の「レビューの確認項目」と、関係する references |

提案や実装には、次をそろえて書く: **何をどう見せるか → AppKit での作り方（API 名、objc2 での名前）→ 制約 → noctis の該当箇所**。

## 原則

1. **内容が主役。** 操作の部品（ツールバー、サイドバー、検索バー）は控えめにし、Web ページの表示を邪魔しない。
   Liquid Glass は内容の上に浮かぶ操作の層だけに使う。
2. **標準の部品を先に使う。** 自前で描く前に、AppKit の部品で済まないか考える。標準の部品は OS の更新や
   ユーザーの設定（ダークモード、アクセントカラー、透明度、文字の大きさ）に自動で追従する。
3. **すべての操作をメニューバーに置く。** ツールバー・右クリックメニュー・ボタンにしかない操作を作らない。
   例外: ⌘1〜⌘9 のタブの切り替えは、項目を隠してショートカットだけ効かせる（`setAllowsKeyEquivalentWhenHidden`。利用者の指示）。
   標準のショートカットの意味は変えない。
4. **キーボードだけで使える。** 入力欄の Enter / Esc、Tab での移動、メニューとショートカットからの操作。
5. **ユーザーの設定に従う。** 「透明度を下げる」「視差効果を減らす」「コントラストを上げる」を尊重する。
6. **一貫させる。** 寸法・角の丸み・余白・アニメーションの時間は、既存の値にそろえる。

## noctis の決まり

### 部品を作る関数
新しく書く前に、既にある関数を使う。

| 用途 | 関数 |
|---|---|
| ボタン・メニュー項目の target / action | `cocoa::TargetAction::set_target_action` |
| メニュー項目 | `cocoa::menu_item`（メニューバーの項目は `menu.rs` の `item`） |
| 文字のボタン | `cocoa::button` |
| SF Symbols の画像、画像だけのボタン | `ui::symbol_image`、`ui::symbol_button`、`ui::secondary_symbol_button` |
| ツールバーのアイコン（13pt）とボタン | `toolbar::toolbar_symbol`、`toolbar_button::ToolbarButton`（項目は `ButtonToolbarItem`） |
| ページの上に浮かべる Glass（ダークテーマでは白いページの上でも黒いまま） | `ui::FloatingGlass`（`refresh_theme` を表示するたびに呼ぶ） |
| ツールバー・サイドバーの背面（デスクトップを透かす） | `ui::chrome_backdrop`、`ui::set_chrome_backdrop_active` |
| 補助のウィンドウ（設定・履歴・ダウンロード・サイトの許可） | `ui::make_panel_window` |
| 上から詰めるスクロールの中身 | `ui::FlippedView` |
| シートの警告 | `WindowController::present_alert_sheet` |

Swift 専用の API（Translation など）は、`crates/shell-macos/swift/` の Swift の橋渡しで C の関数にして呼ぶ
（`build.rs` がビルドする。Rust 側の入口は `translate.rs`）。それ以外は Swift を使わず objc2 で書く。

objc2 が unsafe にしている呼び出しで、前提が型だけで成り立つものは `cocoa.rs` に足して安全な関数にする。
前提を呼び出し側が守る必要があるもの（KVO、delegate、非公開 API）は、その場で `// SAFETY:` を付けて書く。

### 寸法と定数
- 寸法・時間・透明度・SF Symbols の名前は、使うモジュールの先頭に `const` で置き、doc コメントで意味を書く。
  複数のモジュールで使うなら `pub(crate)` にして共有する。
- いまの値: サイドバー 160〜480pt（既定 240pt、ドラッグで変える。コンパクト 52pt）、タブの行 32pt、アドレスバーの高さ 24pt（ツールバーの上下に 8pt ずつ余白、角の丸みはタブの行と同じ 8pt、文字 13pt で Safari と同じ。ツールバーは項目を約 23pt に抑えるので `ui::OverflowView` に入れてはみ出させる）、
  ツールバーのボタン 29pt 四方（アイコン 13pt、ホバーの背景の角 6pt、中心は 31pt おき）、
  一覧の行やパネルの角の丸み 8〜10pt、ファビコン 16pt、アニメーション 0.15〜0.25 秒。新しい部品はこれにそろえる。
- ツールバーとサイドバーの見た目（透け具合、アイコンの大きさ・間隔、ホバー）は Zen ブラウザに合わせている。
  変えるときは Zen と並べて測る。

### 文言（日本語）
- UI の言語は日本語。です・ます調にせず、短い動詞句か名詞にする（「新しいタブ」「履歴を消去…」）。
- 押すとさらに入力や確認を求める項目は、末尾に「…」（三点リーダー 1 文字）を付ける。
- 画像だけのボタンには、`accessibilityDescription`（`symbol_image` の第 2 引数）とツールチップを付ける。
- 確認のシートは、題名に何が起きるかを書き、取り消せない操作のボタンは動詞にする（「消去」）。
- 欄の幅に収まるか、いちばん長い文言で確かめる（収まらないなら幅か文言を変える）。
- 狭い欄に出す短い状態の表示（件数の欄の「Not found」など）は、英語でよい。
  メニュー、ボタン、ダイアログ、ツールチップは日本語にする。

### ウィンドウの種類
- テーマ（システム / ライト / ダーク）は設定で選び、`settings::Theme::apply` でアプリ全体の外観にする。
  テーマを切り替えたら `refresh_chrome_backdrop` を呼び、テーマで作り分けているものを合わせる。
- 通常とプライベート（`WindowKind`）。プライベートは暗い外観と紫のアドレスバーで見分ける。
  新しい部品も `is_private()` を見て、見分けが崩れないか確かめる。

## レビューの確認項目

UI を変えたら、ビルドして `.app` を起動し、画面で確かめる（スクリーンショットはウィンドウだけを撮る）。

- [ ] ライト／ダーク × 通常／プライベートの 4 通りで、文字が読め、区切りが見える
- [ ] ウィンドウが非アクティブのときの見た目が不自然でない
- [ ] サイドバーの表示／非表示／コンパクト、ターミナルとエージェントの表示／非表示、ウィンドウの縮小で崩れない
- [ ] 文言が欄に収まる（切れない）
- [ ] メニューバーから同じ操作ができ、ショートカットが効く。キーボードだけで操作できる
- [ ] 画像だけのボタンに説明があり、VoiceOver で読み上げられる
- [ ] 「透明度を下げる」「視差効果を減らす」「コントラストを上げる」を入れても使える
- [ ] Liquid Glass を内容の上に使っていない、Glass を重ねていない
- [ ] `cargo clippy` の警告が 0 件

## HIG（根拠）

- [Designing for macOS](https://developer.apple.com/design/human-interface-guidelines/designing-for-macos)
- [Layout](https://developer.apple.com/design/human-interface-guidelines/layout)、
  [Writing](https://developer.apple.com/design/human-interface-guidelines/writing)
- 各分野のページは references の末尾に挙げる
