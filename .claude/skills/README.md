# Claude Code の skill

| skill | 内容 |
|---|---|
| `rust-best-practices` | Rust を書く・直すときの指針 |
| `rust-review` | Rust のコードレビューの手順 |
| `noctis-ui` | noctis の AppKit UI を作る・変えるときの指針の設計・変更・レビューの指針（HIG の原則、AppKit での作り方、noctis の決まり、Liquid Glass） |

`rust-best-practices` と `rust-review` は [morganlinton/BeautifulRust](https://github.com/morganlinton/BeautifulRust)
（MIT License、各ディレクトリの LICENSE を参照）の
コミット `355776404b0a115df476401f86e3cbe2bc9cd15d` から、`SKILL.md` と `references/` だけを写したもの。
更新するときは同じリポジトリから写し直す。

`noctis-ui` は noctis のために書いたもの（リポジトリと同じ MPL-2.0）。HIG は本文を写さず、リンクで参照する。API 名は macOS 26.5 SDK のヘッダーと
objc2-app-kit 0.3.2 で確かめてある。SDK や objc2 を上げたら確かめ直す。
