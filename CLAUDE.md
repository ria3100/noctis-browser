# CLAUDE.md

noctis は macOS 用の Web ブラウザ（WebKit、Rust + objc2）。概要と構成は README.md、機能は docs/FEATURES.md。

## ビルドと確認

```sh
nix develop -c bash -c 'cargo fmt --all; cargo clippy -q --workspace --all-targets --message-format=short; cargo test -q --workspace; scripts/bundle.sh'
```

- clippy の警告は 0 件にする（pedantic を有効にしている。設定は Cargo.toml の `[workspace.lints]` と clippy.toml）。
- UI を変えたら、`.app` を起動して画面で確かめる。試すときは `NOCTIS_TEMPORARY_PROFILE=1` で起動し、利用者のデータに触れない。
- libghostty がない場合は、先に `scripts/build-libghostty.sh` を実行する。

## 前提

- 対応は macOS 26 以上、Apple Silicon だけ。古い OS の分岐や API は書かない。
- バインディングは objc2 0.6、objc2-app-kit / objc2-web-kit 0.3。API の名前と型は `~/.cargo/registry/src/*/objc2-*-0.3.2/src/generated/` で確かめる。
- UI の言語は日本語。コメントと doc コメントも日本語で書く。

## コードの決まり

- unsafe ブロックには、前提を書いた `// SAFETY:` コメントを付ける。前提が型だけで成り立つ Apple の API は、`shell-macos/src/cocoa.rs` に安全な関数として足す。
- lint を抑えるときは `#[expect(clippy::名前, reason = "…")]` を最小の範囲に付ける（`allow` は使わない）。
- `define_class!` のメソッドの中では、bool やオブジェクトを途中で return しない。
- 寸法・時間・透明度などの値は、モジュールの先頭に doc コメント付きの `const` で置く。
- 用語は「スペース」（コードは `space`）。旧名の `workspace` は、古いデータを読む処理だけに残す。
- 新しいファイルの先頭には MPL-2.0 のヘッダーを付ける。

## スキル

`.claude/skills/` に、このリポジトリ用のスキルがある。

- `noctis-ui`: AppKit の UI を設計・変更・レビューするとき（部品を作る関数の一覧、寸法、文言の決まり、画面構成の説明）。UI を変えたら、その references も更新する。
- `rust-best-practices` / `rust-review`: Rust を書く・レビューするとき。
