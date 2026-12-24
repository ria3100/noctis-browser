// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Detects possibly irreversible actions, which the user is asked to confirm once with the reason
// shown: buttons labelled purchase/delete etc., password or card input, and submitting forms
// containing them. The app words the reasons in the UI language.
import type { Risk } from "../generated/Risk.ts";
import type { RiskReason } from "../generated/RiskReason.ts";
import { isSecretField, secretKind } from "../shared/secret.ts";
import { clean } from "../shared/text.ts";
import { resolvePoint } from "./actions.ts";
import {
  activeElement,
  attribute,
  closestTo,
  descendants,
  documentBody,
  formControls,
  innerText,
  isContentEditable,
  matchesSelector,
  tagName,
  title,
} from "./dom.ts";
import { label as outlineLabel } from "./outline.ts";
import { element, remember } from "./refs.ts";

// Words for purchases, payments, deletion, cancellation and transfers in the UI languages, matched
// anywhere in a label after normalizing it (`normalizeLabel`). A leading `^` matches only at the
// start of a word, a trailing `$` only at its end, and a leading `=` only the whole label, for
// words such as "remove" that also name harmless controls ("Remove filter").
const RISKY_WORD_LIST = [
  // ja
  "購入",
  "注文",
  "支払",
  "決済",
  "送金",
  "振込",
  "振り込",
  "削除",
  "退会",
  "解約",
  "申し込",
  "申込",
  "契約",
  "購読する",
  "定期購入",
  "寄付",
  "出金",
  "引き出す",
  "アカウントを無効",
  "消去",
  "ゴミ箱を空",
  "レジに進む",
  "登録を解除",
  "メンバーシップをキャンセル",
  "サブスクリプションをキャンセル",
  // en
  "purchase",
  "buy",
  "place order",
  "checkout",
  "pay",
  "payment",
  "delete",
  "unsubscribe",
  "close account",
  "cancel subscription",
  "transfer",
  "send money",
  "place your order",
  "submit order",
  "confirm order",
  "complete order",
  "complete purchase",
  "order now",
  "=check out",
  "check out now",
  "proceed to check out",
  "^subscribe",
  "^donat",
  "^withdraw",
  "=remove",
  "remove account",
  "remove card",
  "remove payment",
  "remove member",
  "remove user",
  "remove permanently",
  "permanently remove",
  "^deactivat",
  "cancel membership",
  "cancel my membership",
  "end membership",
  "cancel my subscription",
  "cancel plan",
  "cancel order",
  "^erase$",
  "erase all",
  "erase data",
  "empty trash",
  "empty the trash",
  "empty bin",
  "empty recycle bin",
  // de
  "^kaufen",
  "kauf abschließen",
  "kauf bestätigen",
  "kostenpflichtig",
  "zahlungspflichtig",
  "bestellen",
  "bezahlen",
  "jetzt zahlen",
  "zahlung bestätigen",
  "zahlung abschließen",
  "verbindlich buchen",
  "jetzt buchen",
  "löschen",
  "kündigen",
  "abo beenden",
  "mitgliedschaft beenden",
  "vertrag beenden",
  "newsletter abmelden",
  "konto schließen",
  "account schließen",
  "konto auflösen",
  "konto deaktivieren",
  "account deaktivieren",
  "überweisen",
  "überweisung senden",
  "überweisung ausführen",
  "geld senden",
  "auszahlen",
  "geld abheben",
  "spenden",
  "^abonnieren",
  "jetzt abonnieren",
  "^spende",
  "geld abheben",
  "=entfernen",
  "konto entfernen",
  "mitgliedschaft kündigen",
  "papierkorb leeren",
  "zur kasse",
  // fr
  "acheter",
  "^commander",
  "passer commande",
  "passer la commande",
  "valider la commande",
  "confirmer la commande",
  "finaliser la commande",
  "payer",
  "valider le paiement",
  "confirmer le paiement",
  "procéder au paiement",
  "effectuer le paiement",
  "supprimer",
  "désabonner",
  "désinscri",
  "résilier",
  "annuler l'abonnement",
  "annuler mon abonnement",
  "mettre fin à l'abonnement",
  "clôturer",
  "fermer le compte",
  "fermer mon compte",
  "désactiver le compte",
  "désactiver mon compte",
  "effectuer un virement",
  "faire un virement",
  "valider le virement",
  "envoyer de l'argent",
  "transférer de l'argent",
  "retirer de l'argent",
  "effectuer un retrait",
  "faire un don",
  "^s'abonner",
  "abonnez-vous",
  "=retirer",
  "annuler l'adhésion",
  "^effacer",
  "vider la corbeille",
  "passer à la caisse",
  "passer au paiement",
  // es
  "comprar",
  "finalizar compra",
  "confirmar compra",
  "completar compra",
  "realizar pedido",
  "confirmar pedido",
  "finalizar pedido",
  "completar pedido",
  "hacer pedido",
  "^pagar",
  "confirmar pago",
  "realizar pago",
  "completar pago",
  "eliminar",
  "borrar",
  "darse de baja",
  "darme de baja",
  "dar de baja",
  "desuscribir",
  "cancelar suscripción",
  "cancelar suscripcion",
  "anular suscripción",
  "finalizar suscripción",
  "cancelar membresía",
  "cancelar plan",
  "cerrar cuenta",
  "cerrar mi cuenta",
  "desactivar cuenta",
  "transferir",
  "realizar transferencia",
  "hacer transferencia",
  "enviar dinero",
  "retirar dinero",
  "retirar fondos",
  "donar ahora",
  "hacer una donación",
  "^suscribir",
  "^suscríbete",
  "^donar",
  "=retirar",
  "=quitar",
  "vaciar papelera",
  "vaciar la papelera",
  "ir a caja",
  "ir a pagar",
  "tramitar pedido",
  // it
  "acquista",
  "compra ora",
  "conferma ordine",
  "effettua ordine",
  "invia ordine",
  "concludi ordine",
  "concludi l'ordine",
  "completa ordine",
  "completa l'ordine",
  "paga ora",
  "paga con",
  "^pagare",
  "conferma pagamento",
  "completa pagamento",
  "procedi al pagamento",
  "elimina",
  "disdici",
  "disdetta",
  "annulla abbonamento",
  "cancella abbonamento",
  "termina abbonamento",
  "annulla iscrizione",
  "annulla l'iscrizione",
  "cancella iscrizione",
  "disiscriviti",
  "chiudi account",
  "chiudi il tuo account",
  "chiudi conto",
  "chiudi il conto",
  "disattiva account",
  "esegui bonifico",
  "disponi bonifico",
  "invia bonifico",
  "trasferisci denaro",
  "trasferisci fondi",
  "invia denaro",
  "preleva",
  "fai una donazione",
  "dona ora",
  "^abbonati",
  "^abbonarsi",
  "=rimuovi",
  "rimuovi account",
  "svuota cestino",
  "svuota il cestino",
  "vai alla cassa",
  // pt
  "finalizar compra",
  "concluir compra",
  "confirmar compra",
  "fazer pedido",
  "confirmar pedido",
  "concluir pedido",
  "pagar agora",
  "confirmar pagamento",
  "efetuar pagamento",
  "concluir pagamento",
  "fazer pix",
  "enviar pix",
  "pagar com pix",
  "transferir via pix",
  "excluir",
  "apagar",
  "deletar",
  "cancelar assinatura",
  "cancelar inscrição",
  "descadastrar",
  "cancelar recebimento",
  "cancelar plano",
  "cancelar renovação",
  "encerrar assinatura",
  "encerrar conta",
  "fechar conta",
  "desativar conta",
  "transferir dinheiro",
  "fazer transferência",
  "enviar dinheiro",
  "sacar dinheiro",
  "solicitar saque",
  "^doar",
  "^assinar",
  "^assine",
  "=remover",
  "remover conta",
  "esvaziar lixeira",
  "esvaziar a lixeira",
  "ir para o pagamento",
  "finalizar pedido",
  // zh-Hans
  "购买",
  "下单",
  "提交订单",
  "确认订单",
  "立即订购",
  "买单",
  "支付",
  "付款",
  "删除",
  "注销账号",
  "注销账户",
  "关闭账号",
  "关闭账户",
  "停用账号",
  "退订",
  "取消订阅",
  "取消自动续费",
  "关闭自动续费",
  "取消续费",
  "取消会员",
  "解约",
  "转账",
  "汇款",
  "提现",
  "充值",
  "打赏",
  "捐款",
  "订阅",
  "捐赠",
  "取款",
  "清空回收站",
  "去结算",
  "结算",
  "移除账号",
  "抹掉",
  // zh-Hant
  "購買",
  "下單",
  "送出訂單",
  "提交訂單",
  "確認訂單",
  "成立訂單",
  "立即訂購",
  "繳費",
  "繳款",
  "刷卡",
  "扣款",
  "刪除",
  "註銷帳號",
  "註銷帳戶",
  "關閉帳號",
  "關閉帳戶",
  "停用帳號",
  "取消訂閱",
  "取消自動續訂",
  "取消續訂",
  "取消會員",
  "終止訂閱",
  "終止合約",
  "轉帳",
  "轉賬",
  "匯款",
  "提領",
  "提款",
  "儲值",
  "訂閱",
  "捐贈",
  "清空垃圾桶",
  "清空資源回收筒",
  "結帳",
  "移除帳號",
  // ko
  "구매",
  "주문",
  "결제",
  "지불",
  "납부",
  "납입",
  "삭제",
  "탈퇴",
  "구독 취소",
  "구독취소",
  "수신 거부",
  "수신거부",
  "멤버십 취소",
  "멤버십취소",
  "플랜 취소",
  "해지하기",
  "구독 해지",
  "계약 해지",
  "멤버십 해지",
  "계좌 해지",
  "계정 폐쇄",
  "계좌 폐쇄",
  "계정 비활성화",
  "송금",
  "이체",
  "출금",
  "인출",
  "기부",
  "후원",
  "구독하기",
  "구독 신청",
  "휴지통 비우기",
  "=제거",
  "계정 삭제",
];

const escape = (text: string): string => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

const pattern = (word: string): string => {
  if (word.startsWith("=")) return `^[\\s\\p{P}]*${escape(word.slice(1))}[\\s\\p{P}]*$`;
  const start = word.startsWith("^");
  const end = word.endsWith("$");
  const core = escape(word.slice(start ? 1 : 0, end ? -1 : undefined));
  return `${start ? "(?<![\\p{L}\\p{N}])" : ""}${core}${end ? "(?![\\p{L}\\p{N}])" : ""}`;
};

const RISKY_WORDS = new RegExp(`(${RISKY_WORD_LIST.map(pattern).join("|")})`, "iu");

/** Text as compared with the words: NFKC, without soft hyphens and zero-width characters. */
export const normalizeLabel = (text: string): string =>
  text
    .normalize("NFKC")
    .replace(/[\u00AD\u180E\u200B-\u200F\u2060-\u2064\uFEFF]/g, "")
    .replaceAll("’", "'")
    .replace(/\s+/g, " ")
    .trim();

export const isRisky = (label: string): boolean => RISKY_WORDS.test(normalizeLabel(label));

/** Characters of a control's text shown to the user as its label. */
const LABEL_LENGTH = 40;

/** Descendants whose names count as a control's text (images, icons, titled elements). */
const NAMED_DESCENDANTS = "img[alt], input[type=image][alt], [aria-label], [title], svg title";

/** Descendants read for names, at most. */
const MAX_NAMED_DESCENDANTS = 20;

/** The text of the nodes assigned to the slots in a control's shadow tree or in the control. */
const slottedText = (el: Element): string => {
  const slots = [
    ...(el instanceof HTMLSlotElement ? [el] : []),
    ...descendants(el, "slot").filter((slot) => slot instanceof HTMLSlotElement),
    ...Array.from(el.shadowRoot?.querySelectorAll("slot") ?? []),
  ];
  return slots
    .flatMap((slot) => slot.assignedNodes({ flatten: true }))
    .map((node) => (node instanceof HTMLElement ? node.innerText : node.textContent) ?? "")
    .join(" ");
};

/**
 * A control's texts, each checked on its own: its visible text and value, the name the page
 * outline shows (aria-labelledby, label elements, alt), its title, the names of images and icons
 * inside it, and text placed in its slots.
 */
const labelParts = (el: Element): string[] => {
  const html = el as HTMLInputElement;
  const named = descendants(el, NAMED_DESCENDANTS).slice(0, MAX_NAMED_DESCENDANTS);
  const parts = [
    el instanceof HTMLElement ? innerText(el) : "",
    isSecretField(el) ? "" : html.value,
    attribute(el, "aria-label"),
    attribute(el, "alt"),
    el instanceof HTMLElement ? title(el) : "",
    el instanceof HTMLElement ? outlineLabel(el) : "",
    ...Array.from(html.labels ?? []).map((l) => l.innerText),
    ...named.map(
      (d) =>
        d.getAttribute("alt") ||
        d.getAttribute("aria-label") ||
        d.getAttribute("title") ||
        (d.localName === "title" ? d.textContent : ""),
    ),
    slottedText(el),
  ];
  return [
    ...new Set(
      parts
        .filter((t): t is string => typeof t === "string" && t.trim() !== "")
        .map((t) => clean(t)),
    ),
  ];
};

/** The label to show when one of the control's texts reads as risky. */
const riskyLabel = (el: Element): string | null => {
  const parts = labelParts(el);
  return parts.some(isRisky) ? clean(parts.join(" "), LABEL_LENGTH) : null;
};

/** The button that submits `form` on Enter in one of its fields: its first submit button. */
const defaultButton = (form: HTMLFormElement): Element | null =>
  formControls(form).find(
    (el) =>
      (el instanceof HTMLButtonElement && el.type === "submit") ||
      (el instanceof HTMLInputElement && (el.type === "submit" || el.type === "image")),
  ) ?? null;

/** Submitting `form` with `submitter` (or its default button). */
const sensitiveForm = (
  form: HTMLFormElement | null | undefined,
  submitter: Element | null,
): RiskReason | null => {
  if (!form) return null;
  const fields = formControls(form);
  if (fields.some((el) => secretKind(el) === "password")) return { kind: "password_form" };
  if (fields.some((el) => isCardField(el))) return { kind: "card_form" };
  const button = submitter ?? defaultButton(form);
  const label = button ? riskyLabel(button) : null;
  return label ? { kind: "risky_form", label } : null;
};

/** Card number, security code or expiry, by autocomplete or by name/id. */
const isCardField = (el: Element): boolean =>
  (el.getAttribute("autocomplete") || "").toLowerCase().startsWith("cc-") ||
  secretKind(el) === "card";

const FRAME_TAGS = new Set(["IFRAME", "FRAME", "EMBED", "OBJECT"]);

const CLICKABLE =
  'button, a, [role="button"], [role="link"], [role="menuitem"], summary, input[type="submit"], input[type="button"], input[type="image"], input[type="reset"]';

/** Whether a control submits its form when pressed. */
const submits = (el: Element): el is HTMLButtonElement | HTMLInputElement =>
  (el instanceof HTMLButtonElement && el.type === "submit") ||
  (el instanceof HTMLInputElement && (el.type === "submit" || el.type === "image"));

/** Pressing `el` (by a click, or Enter or Space while it has focus). */
const pressReason = (el: Element): RiskReason | null => {
  // A press inside a frame lands on an element this document cannot see.
  if (FRAME_TAGS.has(tagName(el))) return { kind: "frame" };
  const clickable = closestTo(el, CLICKABLE) ?? el;
  for (const candidate of new Set([el, clickable])) {
    const label = riskyLabel(candidate);
    if (label) return { kind: "risky_button", label };
  }
  return submits(clickable) && clickable.form ? sensitiveForm(clickable.form, clickable) : null;
};

/** Enter or Space on the focused element. */
// Names and characters that act as Enter or Space: synthetic events give "\r" the key code 13,
// which pages that check key codes read as Enter.
const ENTER_KEYS = new Set(["enter", "return", "numpadenter", "\r", "\n", "\r\n"]);
const SPACE_KEYS = new Set([" ", "space", "spacebar", "\u00a0"]);

const keyReason = (el: Element, key: string): RiskReason | null => {
  const name = key.length === 1 ? key : key.toLowerCase();
  const enter = ENTER_KEYS.has(name);
  if (!enter && !SPACE_KEYS.has(name)) return null;
  if (FRAME_TAGS.has(tagName(el))) return { kind: "frame" };
  if (matchesSelector(el, CLICKABLE)) return pressReason(el);
  if (!enter) return null;
  // Enter inserts a line in text areas and editable content.
  if (el instanceof HTMLTextAreaElement || (el instanceof HTMLElement && isContentEditable(el))) {
    return null;
  }
  // Elsewhere in a form, Enter submits it with its default button.
  return sensitiveForm(formOf(el), null);
};

/** The form a control belongs to, or the form around an element (a form itself included). */
const formOf = (el: Element): HTMLFormElement | null =>
  el instanceof HTMLFormElement
    ? el
    : ((el as HTMLInputElement).form ?? (closestTo(el, "form") as HTMLFormElement | null));

const none = (target: Element | null): Risk => ({
  reason: null,
  target: target ? remember(target) : null,
});

/**
 * Whether the action may be irreversible, and the element it would reach (as a ref), which is
 * checked again after the user answers so that a changed page does not receive the action.
 */
export const risk = (
  tool: string,
  ref: string | null,
  x: number | null,
  y: number | null,
  submit: boolean,
  key: string | null = null,
): Risk => {
  if (tool === "press_key") {
    const focused = activeElement();
    if (!focused || focused === documentBody()) return none(null);
    return {
      reason: keyReason(focused, key ?? (submit ? "Enter" : "")),
      target: remember(focused),
    };
  }
  if (tool === "click") {
    if (!ref && (x === null || y === null)) return none(null);
    // The element a real click reaches: the topmost one at the point.
    const hit = resolvePoint(ref, x, y).el;
    const own = ref ? element(ref) : hit;
    const body = documentBody();
    if (hit === body && own === body) return none(hit);
    return {
      reason: pressReason(hit) ?? (own === hit ? null : pressReason(own)),
      target: remember(hit),
    };
  }
  const el = ref ? element(ref) : null;
  if (!el || el === documentBody()) return none(el);
  let reason: RiskReason | null = null;
  if (tool === "type") {
    if (secretKind(el) === "password") reason = { kind: "password_input" };
    else if (isCardField(el)) reason = { kind: "card_input" };
    // A line break typed into a one-line field may act as Enter.
    else if (submit || (key === "Enter" && el instanceof HTMLInputElement)) {
      reason = FRAME_TAGS.has(tagName(el)) ? { kind: "frame" } : sensitiveForm(formOf(el), null);
    }
  }
  return { reason, target: remember(el) };
};
