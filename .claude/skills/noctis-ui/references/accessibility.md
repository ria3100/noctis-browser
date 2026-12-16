# アクセシビリティ・キーボード・動き

## 1. キーボード操作

**考え方**: マウスなしで、すべての操作ができるようにする。

- **メニューとショートカット**: どの操作もメニューバーから呼べ、よく使うものにはショートカットがある（`menu.rs`）。
  標準のショートカットの意味は変えない。
- **入力欄**: Enter で確定、Esc で取り消しか閉じる。ページ内検索は Enter で次、⇧Enter で前、Esc で閉じる。
- **フォーカスの移動**: Tab で部品を順に移れる。自前のビューでキーを受けるなら `acceptsFirstResponder` を返し、
  フォーカス中であることが見えるようにする。
- **ターミナル**: キー入力は libghostty に渡す（`terminal.rs`）。ブラウザのショートカットと重なるキーは、
  どちらが受けるかを決めて一貫させる。

## 2. VoiceOver

- 標準の部品は自動で読み上げられる。自前の部品は、役割と名前を付ける。

| 用途 | objc2（`NSAccessibilityProtocols` の setter） |
|---|---|
| 名前 | `setAccessibilityLabel` |
| 役割（ボタン、行など） | `setAccessibilityRole` |
| 補足の説明 | `setAccessibilityHelp` |
| 読み上げの対象にする／しない | `setAccessibilityElement` |

- 画像だけのボタンは `symbol_image` の説明（第 2 引数）がそのまま読み上げられる。「ボタン」は付けない（役割で伝わる）。
- 自前の一覧（サイドバーのタブなど）は、行ごとに名前（タブの題名）と選択中かどうかが伝わるようにする。
- 飾りの画像は読み上げの対象から外す。

## 3. 表示の設定

`NSWorkspace::sharedWorkspace()` で読み、変わったら `NSWorkspace` の通知センターで
`NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification` を受けて見直す。

| 設定 | メソッド | すること |
|---|---|---|
| 透明度を下げる | `accessibilityDisplayShouldReduceTransparency` | 自前の半透明の塗りを不透明にする（標準の部品と Glass は自動。`ui::chrome_backdrop` の `NSVisualEffectView` も自動で不透明になる） |
| 視差効果を減らす | `accessibilityDisplayShouldReduceMotion` | 移動や拡大のアニメーションをやめるか、短いフェードにする |
| コントラストを上げる | `accessibilityDisplayShouldIncreaseContrast` | 薄い区切り線や淡い塗りを濃くする |
| 色以外でも区別 | `accessibilityDisplayShouldDifferentiateWithoutColor` | 色だけで状態を表さない（記号や文字を添える） |

## 4. 動き

- アニメーションは状態の変化を伝えるためだけに使う。時間は 0.15〜0.25 秒
  （`SIDEBAR_ANIMATION_DURATION`、`TERMINAL_ANIMATION_DURATION`、`TAB_MOVE_ANIMATION_DURATION`）。
- 「視差効果を減らす」が入っていたら、移動のアニメーションは即時の切り替えかフェードにする。
- 操作をアニメーションの終わりまで待たせない（アニメーション中でも次の操作を受ける）。

## HIG

[Accessibility](https://developer.apple.com/design/human-interface-guidelines/accessibility)、
[Keyboards](https://developer.apple.com/design/human-interface-guidelines/keyboards)、
[VoiceOver](https://developer.apple.com/design/human-interface-guidelines/voiceover)、
[Motion](https://developer.apple.com/design/human-interface-guidelines/motion)
