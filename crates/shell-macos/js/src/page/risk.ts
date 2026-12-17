// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Detects possibly irreversible actions, which the user is asked to confirm once with the reason
// shown: buttons labelled purchase/delete etc., password or card input, and submitting forms
// containing them. Reasons are shown in the (Japanese) UI.
import type { Risk } from "../generated/Risk.ts";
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

const sensitiveForm = (form: HTMLFormElement | null | undefined): string | null => {
  if (!form) return null;
  if (form.querySelector('input[type="password"]')) return "パスワードを含むフォームの送信";
  if (
    form.querySelector(
      '[autocomplete^="cc-"], input[name*="card" i], input[name*="cvc" i], input[name*="cvv" i]',
    )
  ) {
    return "カード情報を含むフォームの送信";
  }
  const button = form.querySelector('[type="submit"], button:not([type="button"])');
  if (button && RISKY_WORDS.test(words(button))) {
    return `「${words(button)}」のフォームの送信（購入・削除などの取り消せない操作かもしれません）`;
  }
  return null;
};

export const risk = (tool: string, ref: string, submit: boolean): Risk => {
  const el = tool === "press_key" ? document.activeElement : element(ref);
  if (!el || el === document.body) return { reason: null };
  if (tool === "type") {
    if (el instanceof HTMLInputElement && el.type === "password") {
      return { reason: "パスワード欄への入力" };
    }
    if ((el.getAttribute("autocomplete") || "").startsWith("cc-")) {
      return { reason: "カード情報の入力" };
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
      return { reason: `「${text}」を押す（購入・削除などの取り消せない操作かもしれません）` };
    }
    const submits = clickable.form && (clickable.type === "submit" || clickable.type === "image");
    return { reason: submits ? sensitiveForm(clickable.form) : null };
  }
  return { reason: sensitiveForm(form) };
};
