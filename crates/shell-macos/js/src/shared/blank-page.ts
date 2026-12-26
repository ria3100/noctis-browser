// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/** More elements than this count as a page with something to show. */
const MAX_ELEMENTS = 200;
/** Media up to this many pixels is a tracking pixel. */
const MIN_MEDIA_AREA = 16;
/** How often to check for what no event tells of, and to ask for a look at the page. */
const CHECK_MS = 200;
const LOOK_MS = 1000;
/** A page still blank after this long is checked less often. */
const CALM_AFTER_MS = 10_000;
const CALM_CHECK_MS = 1000;
const CALM_LOOK_MS = 3000;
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

/**
 * Resolves to true once the page is no longer blank, or to false when it is time to look at it,
 * since it may draw in ways this script cannot see. While the page is hidden only its changes are
 * watched; a look is due when it is shown.
 */
export const filled = (page: Document): Promise<boolean> =>
  new Promise((resolve) => {
    let checks = 0;
    let look = 0;
    const observer = new MutationObserver(() => check());
    const end = (result: boolean) => {
      observer.disconnect();
      stopTimers();
      page.removeEventListener("load", check, true);
      page.removeEventListener("visibilitychange", visibilityChanged);
      resolve(result);
    };
    const check = () => {
      if (!isBlank(page)) {
        end(true);
      }
    };
    const stopTimers = () => {
      window.clearInterval(checks);
      window.clearTimeout(look);
    };
    const startTimers = () => {
      const calm = performance.now() > CALM_AFTER_MS;
      checks = window.setInterval(check, calm ? CALM_CHECK_MS : CHECK_MS);
      look = window.setTimeout(() => end(false), calm ? CALM_LOOK_MS : LOOK_MS);
    };
    const visibilityChanged = () => {
      if (page.hidden) {
        stopTimers();
      } else {
        end(!isBlank(page));
      }
    };
    observer.observe(page, {
      attributes: true,
      characterData: true,
      childList: true,
      subtree: true,
    });
    // Style sheets and images that arrive later.
    page.addEventListener("load", check, true);
    page.addEventListener("visibilitychange", visibilityChanged);
    if (!page.hidden) {
      startTimers();
    }
    check();
  });
