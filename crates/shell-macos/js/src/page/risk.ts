// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Detects possibly irreversible actions, which the user is asked to confirm once with the reason
// shown: buttons labelled purchase/delete etc., password or card input, and submitting forms
// containing them. The app words the reasons in the UI language.
import type { Risk } from "../generated/Risk.ts";
import type { RiskReason } from "../generated/RiskReason.ts";
import { isSecretField } from "../shared/secret.ts";
import { clean } from "../shared/text.ts";
import { element } from "./refs.ts";

export const RISKY_WORDS =
  /(購入|注文|支払|決済|送金|振込|振り込|削除|退会|解約|申し込|申込|契約|purchase|buy|place order|checkout|pay|payment|delete|unsubscribe|close account|cancel subscription|transfer|send money)/i;

const words = (el: Element): string => {
  const html = el as HTMLInputElement;
  return clean(
    [
      html.innerText,
      isSecretField(el) ? "" : html.value,
      el.getAttribute?.("aria-label"),
      html.title,
    ]
      .filter((t): t is string => typeof t === "string" && t !== "")
      .join(" "),
    40,
  );
};

const sensitiveForm = (form: HTMLFormElement | null | undefined): RiskReason | null => {
  if (!form) return null;
  if (form.querySelector('input[type="password"]')) return { kind: "password_form" };
  if (
    form.querySelector(
      '[autocomplete^="cc-"], input[name*="card" i], input[name*="cvc" i], input[name*="cvv" i]',
    )
  ) {
    return { kind: "card_form" };
  }
  const button = form.querySelector('[type="submit"], button:not([type="button"])');
  if (button && RISKY_WORDS.test(words(button))) {
    return { kind: "risky_form", label: words(button) };
  }
  return null;
};

export const risk = (
  tool: string,
  ref: string | null,
  x: number | null,
  y: number | null,
  submit: boolean,
): Risk => {
  const el =
    tool === "press_key"
      ? document.activeElement
      : ref
        ? element(ref)
        : x !== null && y !== null
          ? document.elementFromPoint(x, y)
          : null;
  if (!el || el === document.body) return { reason: null };
  if (tool === "type") {
    if (el instanceof HTMLInputElement && el.type === "password") {
      return { reason: { kind: "password_input" } };
    }
    if ((el.getAttribute("autocomplete") || "").startsWith("cc-")) {
      return { reason: { kind: "card_input" } };
    }
  }
  if (tool === "select_option" || ((tool === "type" || tool === "press_key") && !submit)) {
    return { reason: null };
  }
  const form = (el as HTMLInputElement).form || el.closest?.("form");
  if (tool === "click") {
    const clickable = (el.closest?.(
      'button, a, [role="button"], input[type="submit"], input[type="button"]',
    ) || el) as HTMLInputElement;
    const text = words(clickable);
    if (text && RISKY_WORDS.test(text)) {
      return { reason: { kind: "risky_button", label: text } };
    }
    const submits = clickable.form && (clickable.type === "submit" || clickable.type === "image");
    return { reason: submits ? sensitiveForm(clickable.form) : null };
  }
  return { reason: sensitiveForm(form) };
};
