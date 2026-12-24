// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// CSS.getMatchedStylesForNode results, shortened for inspect_element.
import { testsValueAttribute } from "../shared/secret.ts";

interface CSSProperty {
  name: string;
  value: string;
  priority?: string;
  implicit?: boolean;
  status?: string;
  /** The declaration as written; missing for longhands a shorthand expands to. */
  text?: string;
}

interface CSSStyle {
  cssProperties?: CSSProperty[];
}

interface CSSRule {
  selectorList?: { selectors?: { text: string }[]; text?: string };
  sourceURL?: string;
  sourceLine?: number;
  origin?: string;
  style?: CSSStyle;
  groupings?: { type?: string; text?: string }[];
}

interface RuleMatch {
  rule: CSSRule;
  matchingSelectors?: number[];
}

export interface MatchedStyles {
  matchedCSSRules?: RuleMatch[];
  pseudoElements?: { pseudoId: string; matches?: RuleMatch[] }[];
  inherited?: { inlineStyle?: CSSStyle; matchedCSSRules?: RuleMatch[] }[];
}

export interface InlineStyles {
  inlineStyle?: CSSStyle;
  attributesStyle?: CSSStyle;
}

interface Declaration {
  name: string;
  value: string;
  important?: true;
  /** "inactive" when a later declaration in the same rule replaces it. */
  status?: string;
}

interface Rule {
  selector: string;
  origin: string;
  source?: string;
  conditions?: string[];
  declarations: Declaration[];
}

const MAX_RULES = 50;
const MAX_INHERITED_RULES = 20;
const MAX_ANCESTORS = 10;
const MAX_DECLARATIONS = 80;

const ORIGINS: Record<string, string> = { regular: "author" };

// Rules from stylesheets list the longhands of each shorthand too; only what is written is kept.
const declarations = (style: CSSStyle | undefined, keep: (name: string) => boolean) => {
  const all = (style?.cssProperties ?? []).filter((p) => !p.implicit && p.status !== "style");
  const written = all.some((p) => p.text) ? all.filter((p) => p.text) : all;
  return written
    .filter((p) => keep(p.name))
    .slice(0, MAX_DECLARATIONS)
    .map((p): Declaration => {
      const out: Declaration = { name: p.name, value: p.value };
      if (p.priority === "important") out.important = true;
      if (p.status && p.status !== "active") out.status = p.status;
      return out;
    });
};

const condition = ({ type = "", text }: { type?: string; text?: string }): string | null => {
  if (!text) return null;
  const at = type.replace(/-rule$/, "").replace(/^media-import$/, "media");
  return at === "style" ? text : `@${at} ${text}`;
};

/** Shortens matched styles; `ancestors` labels the inherited entries, parent first. */
export const shortenStyles = (
  matched: MatchedStyles,
  inline: InlineStyles,
  inheritedProperties: Set<string>,
  ancestors: string[],
  hideValueRules: boolean,
) => {
  let withheld = 0;
  const rule = (match: RuleMatch, keep: (name: string) => boolean): Rule | null => {
    const { rule: r } = match;
    const all = r.selectorList?.selectors ?? [];
    if (
      hideValueRules &&
      testsValueAttribute(r.selectorList?.text ?? all.map((s) => s.text).join())
    ) {
      withheld += 1;
      return null;
    }
    const chosen = (match.matchingSelectors ?? []).map((i) => all[i]?.text).filter(Boolean);
    const out: Rule = {
      selector: chosen.length ? chosen.join(", ") : (r.selectorList?.text ?? ""),
      origin: ORIGINS[r.origin ?? ""] ?? r.origin ?? "author",
      declarations: declarations(r.style, keep),
    };
    if (r.sourceURL) out.source = `${r.sourceURL}:${(r.sourceLine ?? 0) + 1}`;
    const conditions = (r.groupings ?? []).map(condition).filter((c): c is string => c !== null);
    if (conditions.length) out.conditions = conditions;
    return out;
  };
  // The protocol lists rules from the lowest priority; the cascade winner comes first here.
  const rules = (matches: RuleMatch[] | undefined, keep: (name: string) => boolean, max: number) =>
    (matches ?? [])
      .toReversed()
      .map((m) => rule(m, keep))
      .filter((r): r is Rule => r !== null && r.declarations.length > 0)
      .slice(0, max);
  const own: (name: string) => boolean = () => true;
  const inherits = (name: string) => inheritedProperties.has(name) || name.startsWith("--");
  const styleRule = (selector: string, origin: string, style: CSSStyle | undefined, keep = own) => {
    const list = declarations(style, keep);
    return list.length ? [{ selector, origin, declarations: list }] : [];
  };

  const result: Record<string, unknown> = {
    rules: [
      ...styleRule("style attribute", "inline", inline.inlineStyle),
      ...rules(matched.matchedCSSRules, own, MAX_RULES),
      ...styleRule("presentational attributes", "attribute", inline.attributesStyle),
    ],
  };
  const pseudo = (matched.pseudoElements ?? [])
    .map((p) => ({ pseudo: p.pseudoId, rules: rules(p.matches, own, MAX_INHERITED_RULES) }))
    .filter((p) => p.rules.length);
  if (pseudo.length) result.pseudo_elements = pseudo;
  const inherited = (matched.inherited ?? [])
    .map((entry, i) => ({
      from: ancestors[i] ?? `ancestor ${i + 1}`,
      rules: [
        ...styleRule("style attribute", "inline", entry.inlineStyle, inherits),
        ...rules(entry.matchedCSSRules, inherits, MAX_INHERITED_RULES),
      ],
    }))
    .filter((entry) => entry.rules.length)
    .slice(0, MAX_ANCESTORS);
  if (inherited.length) result.inherited = inherited;
  if (withheld) result.withheld_rules = withheld;
  return result;
};
