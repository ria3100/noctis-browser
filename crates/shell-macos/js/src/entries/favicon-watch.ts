// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Watches icon <link>s. Reports the initial URL (page script may already have swapped it), then,
// after a short debounce on changes, reports the URL only when it differs.
import { faviconHref } from "../shared/favicon.ts";
import { post } from "../shared/messages.ts";

let last = faviconHref();
post("noctisFavicon", last);
let waiting = false;
const check = () => {
  waiting = false;
  const href = faviconHref();
  if (href !== last) {
    last = href;
    post("noctisFavicon", href);
  }
};
new MutationObserver(() => {
  if (!waiting) {
    waiting = true;
    setTimeout(check, 300);
  }
}).observe(document.head || document.documentElement, {
  childList: true,
  subtree: true,
  attributes: true,
  attributeFilter: ["href", "rel"],
});
