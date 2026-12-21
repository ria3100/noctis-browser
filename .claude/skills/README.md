# Claude Code skills

| Skill | Description |
|---|---|
| `rust-best-practices` | Guidelines for writing and fixing Rust |
| `rust-review` | Procedure for reviewing Rust code |
| `noctis-ui` | Guidelines for designing, changing and reviewing the Noctis AppKit UI (HIG principles, building with AppKit, Noctis conventions, Liquid Glass) |

`rust-best-practices` and `rust-review` are copies of only `SKILL.md` and `references/` from
[morganlinton/BeautifulRust](https://github.com/morganlinton/BeautifulRust)
(MIT License; see the LICENSE in each directory) at commit `355776404b0a115df476401f86e3cbe2bc9cd15d`.
To update them, copy them again from the same repository.

`noctis-ui` was written for Noctis (MPL-2.0, same as the repository). It links to the HIG instead of copying its text. API names were checked against the macOS 26.5 SDK headers and
objc2-app-kit 0.3.2. Recheck them after upgrading the SDK or objc2.
