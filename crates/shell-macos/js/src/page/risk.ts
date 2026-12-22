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
import { activeElement, elementAt } from "./dom.ts";

// Words for purchases, payments, deletion, cancellation and transfers in the UI languages, matched
// anywhere in a label (with `’` read as `'`). A leading `^` matches only at the start of a word.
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
];

const pattern = (word: string): string => {
  const escaped = word.replace(/^\^/, "").replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  return word.startsWith("^") ? `(?<!\\p{L})${escaped}` : escaped;
};

const RISKY_WORDS = new RegExp(`(${RISKY_WORD_LIST.map(pattern).join("|")})`, "iu");

export const isRisky = (label: string): boolean => RISKY_WORDS.test(label.replaceAll("’", "'"));

/** Characters of a control's text shown to the user as its label. */
const LABEL_LENGTH = 40;

/** All of a control's text, uncut, for the risky-word check. */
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
    Infinity,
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
  const text = button ? words(button) : "";
  if (isRisky(text)) {
    return { kind: "risky_form", label: clean(text, LABEL_LENGTH) };
  }
  return null;
};

/** Card number, security code or expiry, by autocomplete or (as sensitiveForm does) by name/id. */
const CARD_NAME = /card.?num|cc.?num|cc.?exp|cvc|cvv|csc/i;
const isCardField = (el: Element): boolean =>
  (el.getAttribute("autocomplete") || "").toLowerCase().startsWith("cc-") ||
  (el instanceof HTMLInputElement && CARD_NAME.test(`${el.name} ${el.id}`));

const FRAME_TAGS = new Set(["IFRAME", "FRAME", "EMBED", "OBJECT"]);

export const risk = (
  tool: string,
  ref: string | null,
  x: number | null,
  y: number | null,
  submit: boolean,
): Risk => {
  const el =
    tool === "press_key"
      ? activeElement()
      : ref
        ? element(ref)
        : x !== null && y !== null
          ? elementAt(x, y)
          : null;
  if (!el || el === document.body) return { reason: null };
  if (tool === "type") {
    if (el instanceof HTMLInputElement && el.type === "password") {
      return { reason: { kind: "password_input" } };
    }
    if (isCardField(el)) {
      return { reason: { kind: "card_input" } };
    }
  }
  if (tool === "select_option" || ((tool === "type" || tool === "press_key") && !submit)) {
    return { reason: null };
  }
  // A click by position or a key press inside a frame lands on an element this document cannot see.
  if (FRAME_TAGS.has(el.tagName)) return { reason: { kind: "frame" } };
  const form = (el as HTMLInputElement).form || el.closest?.("form");
  if (tool === "click") {
    const clickable = (el.closest?.(
      'button, a, [role="button"], input[type="submit"], input[type="button"]',
    ) || el) as HTMLInputElement;
    const text = words(clickable);
    if (text && isRisky(text)) {
      return { reason: { kind: "risky_button", label: clean(text, LABEL_LENGTH) } };
    }
    const submits = clickable.form && (clickable.type === "submit" || clickable.type === "image");
    return { reason: submits ? sensitiveForm(clickable.form) : null };
  }
  return { reason: sensitiveForm(form) };
};
