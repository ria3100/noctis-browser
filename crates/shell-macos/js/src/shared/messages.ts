// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Script message handlers registered by the app (WKScriptMessageHandler).
interface MessageHandlers {
  noctisFavicon: string;
  noctisPasswordField: boolean;
  /** A JSON-encoded `DownloadsMessage`. */
  noctisDownloads: string;
}

declare global {
  interface Window {
    webkit: {
      messageHandlers: {
        [K in keyof MessageHandlers]: { postMessage(body: MessageHandlers[K]): void };
      };
    };
  }
}

export const post = <K extends keyof MessageHandlers>(name: K, body: MessageHandlers[K]): void => {
  // oxlint-disable-next-line unicorn/require-post-message-target-origin -- WebKit message handler, not window.postMessage
  window.webkit.messageHandlers[name].postMessage(body);
};
