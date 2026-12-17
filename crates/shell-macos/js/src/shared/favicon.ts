// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/** The page's icon URL, defaulting to /favicon.ico. */
export const faviconHref = (): string => {
  const links = [
    ...document.querySelectorAll<HTMLLinkElement>(
      'link[rel~="icon"], link[rel="apple-touch-icon"]',
    ),
  ];
  const link = links.find((l) => /(^|\s)icon(\s|$)/i.test(l.rel)) || links[0];
  return link ? link.href : new URL("/favicon.ico", location.href).href;
};
