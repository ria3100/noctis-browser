// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Reports whether the page has a password field; rechecks shortly after each DOM change and
// reports only when the result changes.
import { post } from "../shared/messages.ts";

let last: boolean | null = null;
let waiting = false;
const check = () => {
  waiting = false;
  const found = !!document.querySelector("input[type=password]");
  if (found !== last) {
    last = found;
    post("noctisPasswordField", found);
  }
};
const later = () => {
  if (!waiting) {
    waiting = true;
    setTimeout(check, 300);
  }
};
new MutationObserver(later).observe(document.documentElement, {
  childList: true,
  subtree: true,
  attributes: true,
  attributeFilter: ["type"],
});
check();
