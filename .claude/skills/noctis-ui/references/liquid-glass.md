# Liquid Glass を AppKit（objc2）で使う

macOS 26 の SDK（26.5）のヘッダーと objc2-app-kit 0.3.2 の生成コードで、名前と型を確かめたものだけを書く。
新しい SDK や objc2 に上げたら、ここも確かめ直す。

## 1. どこに使うか

- **操作の層だけに使う。** ツールバー、サイドバー、浮かぶ検索バーやボタンの群れなど、内容の上に浮かぶ部品。
  内容そのもの（Web ビュー、一覧の行、設定の本文）には使わない。
- **重ねない。** Glass の上に Glass を置くと読みにくくなる。Glass の中身は文字・記号・普通の部品にする。
- **色は控えめに。** `tintColor` は、主要な操作 1 つを目立たせるときだけに使う。
  プライベートウィンドウの紫のように、状態を示すための色付けは今のやり方（アドレスバーの塗り）を保つ。
- **標準の部品を先に使う。** ツールバー（`NSToolbar`）、メニュー、ポップオーバー、シートは、
  macOS 26 の SDK でビルドすれば自動で新しい見た目になる。自前の Glass は、標準の部品でできないときだけ使う。

## 2. API の対応

| 用途 | Objective-C | objc2（`objc2_app_kit`） | 対応 OS |
|---|---|---|---|
| 中身を Glass に入れるビュー | `NSGlassEffectView` | `NSGlassEffectView`（`setContentView`、`setCornerRadius`、`setTintColor`、`setStyle`） | 26.0 |
| Glass の種類 | `NSGlassEffectViewStyleRegular` / `Clear` | `NSGlassEffectViewStyle::Regular` / `Clear` | 26.0 |
| 近くの Glass をまとめる | `NSGlassEffectContainerView` | `NSGlassEffectContainerView`（`setContentView`、`setSpacing`） | 26.0 |
| Glass のボタン | `NSBezelStyleGlass` | `NSBezelStyle::Glass` | 26.0 |
| ボタンの形 | `NSControlBorderShape` | `NSButton::setBorderShape` | 26.0 |
| 小さめの部品の寸法 | `prefersCompactControlSizeMetrics` | `NSView::setPrefersCompactControlSizeMetrics` | 26.0 |
| 特大の部品 | `NSControlSizeExtraLarge` | `NSControlSize::ExtraLarge` | 26.0 |
| ツールバー項目の強調 | `NSToolbarItemStyle`（`Prominent` など）、`backgroundTintColor` | `NSToolbarItem::setStyle`、`setBackgroundTintColor` | 26.0 |
| 内容をタイトルバーやサイドバーの下まで伸ばす | `NSBackgroundExtensionView` | `NSBackgroundExtensionView`（`setContentView`、`setAutomaticallyPlacesContentView`） | 26.0 |
| スクロール端のぼかし | `NSScrollEdgeEffectStyle`、`preferredScrollEdgeEffectStyle` | objc2-app-kit 0.3.2 には**ない**（使うなら `msg_send!` と `respondsToSelector:` の確認が必要） | 26.1 |

`NSGlassEffectView` の注意（ヘッダーより）: Glass に入ると保証されるのは `contentView` だけ。
ほかに `addSubview` したビューの重なり順は保証されない。中身は 1 つのビューにまとめて `contentView` に入れる。

`NSGlassEffectContainerView` の `spacing` は既定 0。0 でも描画はまとめられ、形は融合しない。
近づいたら形を融合させたいときだけ値を大きくする。

## 3. macOS 15.4 との両立

noctis は macOS 15.4 以上で動く。macOS 26 の API は、OS を確かめてから呼ぶ。

```rust
use objc2::available;

if available!(macos = 26.0) {
    let glass = NSGlassEffectView::new(mtm);
    glass.setCornerRadius(CORNER_RADIUS);
    glass.setContentView(Some(&content));
    container.addSubview(&glass);
} else {
    // macOS 15: 今までの見た目
    let effect = NSVisualEffectView::new(mtm);
    effect.setMaterial(NSVisualEffectMaterial::Popover);
    effect.addSubview(&content);
    container.addSubview(&effect);
}
```

- 分岐は 1 か所の関数にまとめ、呼び出し側は OS を気にしなくてよいようにする
  （例: `ui::make_floating_background(mtm, content) -> Retained<NSView>`）。
- objc2-app-kit にないメソッド（`preferredScrollEdgeEffectStyle` など）は、
  `webkit::responds_to` で確かめてから `msg_send!` で呼ぶ。
- 15.x で崩れないかは手元で確かめにくい。分岐の両側をコードで読み比べ、15.x 側は今までのコードを残す形にする。

## 4. noctis でいま自前の背景を使っているところ

macOS 26 の見た目に合わせるときに見直す候補。

| 場所 | 今の作り |
|---|---|
| `window/mod.rs` ツールバーの背景 | `NSVisualEffectView`（`Popover`、`FollowsWindowActiveState`） |
| `window/sidebar.rs` サイドバー | `NSVisualEffectView`（`Popover`、`FollowsWindowActiveState`） |
| `find_bar.rs` ページ内検索のバー | `NSBox` の塗り（`windowBackgroundColor`）と枠（`separatorColor`）、角の丸み 10pt |
| `suggestions.rs` アドレスバーの候補 | 子ウィンドウに `NSVisualEffectView`（`Menu`）、角の丸み 10pt |

浮かぶ部品（検索バー、候補）は Glass の候補になる。ツールバーとサイドバーは、
まず自前の背景をやめて標準の見た目に任せられないかを考える。
