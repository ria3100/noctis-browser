// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Each entry becomes one self-contained IIFE in dist/, embedded into the app by src/scripts.rs.
// Entries with a default export are assigned to `noctisMain`, which Rust wraps into an expression.
import { defineConfig, type RolldownOptions } from "rolldown";

const sideEffect = [
  "page-agent",
  "devtools",
  "cookie-consent",
  "favicon-watch",
  "password-watch",
  "downloads-page",
];
const valued = [
  "favicon",
  "selection",
  "translation-collect",
  "translation-bilingual",
  "picture-in-picture",
  "page-text-sample",
  "page-is-blank",
  "page-filled",
];

const build = (name: string, valuedEntry: boolean): RolldownOptions => ({
  input: `src/entries/${name}.ts`,
  output: {
    file: `dist/${name}.js`,
    format: "iife",
    ...(valuedEntry ? { name: "noctisMain", exports: "default" as const } : {}),
    banner: "// Generated from crates/shell-macos/js by `pnpm build`. Do not edit.",
  },
});

export default defineConfig([
  ...sideEffect.map((name) => build(name, false)),
  ...valued.map((name) => build(name, true)),
]);
