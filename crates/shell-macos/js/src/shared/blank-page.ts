// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/** More elements than this count as a page with something to show. */
const MAX_ELEMENTS = 200;
/** Media up to this many pixels is a tracking pixel. */
const MIN_MEDIA_AREA = 16;
const POLL_MS = 200;
const INVISIBLE = "script, style, template, noscript, link, meta, title, base";
const DRAWS_ITSELF =
  "img, svg, canvas, video, audio, iframe, object, embed, input, button, select, textarea, progress, meter, hr";

const hasBackground = (element: Element): boolean => {
  const style = getComputedStyle(element);
  const color = style.backgroundColor;
  return (
    (color !== "" && color !== "transparent" && color !== "rgba(0, 0, 0, 0)") ||
    (style.backgroundImage !== "" && style.backgroundImage !== "none")
  );
};

const hasText = (element: Element): boolean =>
  [...element.childNodes].some(
    (node) => node.nodeType === Node.TEXT_NODE && (node.nodeValue ?? "").trim() !== "",
  );

const draws = (element: Element): boolean => {
  if (element.matches(INVISIBLE) || !element.checkVisibility()) {
    return false;
  }
  const { width, height } = element.getBoundingClientRect();
  if (element.matches(DRAWS_ITSELF)) {
    return width * height > MIN_MEDIA_AREA;
  }
  // A custom element may draw in a shadow tree that is closed to this script.
  return (
    hasText(element) ||
    element.shadowRoot !== null ||
    element.localName.includes("-") ||
    (width * height > 0 && hasBackground(element))
  );
};

/**
 * Whether the page shows only the web view's own background. In doubt it is not blank, and text
 * that is merely transparent counts as shown.
 */
export const isBlank = (page: Document): boolean => {
  const { body, documentElement: root } = page;
  if (root?.localName !== "html" || body?.localName !== "body") {
    return false;
  }
  if (body.getElementsByTagName("*").length > MAX_ELEMENTS) {
    return false;
  }
  return !hasBackground(root) && ![body, ...body.querySelectorAll("*")].some(draws);
};

/** Resolves once the page is no longer blank. */
export const filled = (page: Document): Promise<void> =>
  new Promise((resolve) => {
    let timer = 0;
    const observer = new MutationObserver(() => check());
    const check = () => {
      if (isBlank(page)) {
        return;
      }
      observer.disconnect();
      window.clearInterval(timer);
      page.removeEventListener("load", check, true);
      resolve();
    };
    observer.observe(page, {
      attributes: true,
      characterData: true,
      childList: true,
      subtree: true,
    });
    // Style sheets and images that arrive later.
    page.addEventListener("load", check, true);
    timer = window.setInterval(check, POLL_MS);
    check();
  });
