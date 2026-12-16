# noctis

macOS 用の Web ブラウザです。エンジンは WebKit（WKWebView）で、Rust から objc2 で AppKit を直接使って作っています。

- 縦のタブとスペース（タブ・サイトのデータ・履歴をスペースごとに分ける）
- 角丸のページと半透明のツールバー・サイドバーの画面
- ウィンドウの下部に Ghostty のターミナル
- 右側のカラムで、手元の AI エージェント（Claude Code・Antigravity）とチャット。エージェントはページを読んだり操作したりできる

機能の一覧は [docs/FEATURES.md](docs/FEATURES.md) を見てください。

## 動作環境

- macOS 26 以上、Apple Silicon
- AI エージェントを使うときは、Claude Code（`claude`）か Antigravity（`agy`）を別にインストールしてログインしておく

## ビルド

開発環境は Nix の flake で用意します（Rust のツールチェーン、macOS 26 の SDK）。

```sh
# 1. 下部のターミナルに使う libghostty をビルドする（初回と、Ghostty を上げたときだけ）
#    Xcode と Metal Toolchain が必要（xcodebuild -downloadComponent MetalToolchain）
scripts/build-libghostty.sh

# 2. ビルドして target/debug/noctis.app にまとめる（--release も使える）
nix develop -c scripts/bundle.sh

# 3. 起動する
open target/debug/noctis.app
```

通知などは .app から起動しないと使えないため、`cargo run` ではなく `scripts/bundle.sh` を使います。ログを見るときは `target/debug/noctis.app/Contents/MacOS/noctis` を直接実行します。

## 構成

| クレート | 役割 |
|---|---|
| `crates/shell-macos` | アプリ本体（AppKit の UI、WebKit、ターミナル、AI のチャット） |
| `crates/core` | OS に依存しない処理（アドレスバーの入力の解釈、検索エンジン、エラーページなど） |
| `crates/storage` | 履歴・ブックマーク・設定の保存（SQLite） |
| `crates/agent` | AI エージェント統合のうち UI に依存しない部分（エージェントとのやりとり、MCP） |
| `crates/agent-bridge` | エージェントが MCP のサーバーとして起動する中継（`noctis-agent`） |
| `crates/ghostty-sys` | libghostty への FFI |

## 開発用の環境変数

| 変数 | 内容 |
|---|---|
| `NOCTIS_TEMPORARY_PROFILE=1` | 終了すると消える一時プロファイルで起動する（設定・タブ・履歴を保存しない） |
| `NOCTIS_SESSION_FILE=<path>` | タブの保存先を変える（一時プロファイルでも、ここには保存する） |
| `NOCTIS_AGENT_DEBUG_*` | AI エージェントの試験用（`crates/shell-macos/src/agent/mod.rs` を参照） |

## ライセンス

[MPL-2.0](LICENSE)
