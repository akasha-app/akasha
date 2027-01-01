import { t } from "./language.ts";
import { callTitle } from "./records.ts";
import type { Mark } from "./ui.tsx";

export interface Rule {
  id: string;
  /** Its place in the file. */
  at: number;
  /** All of it in one line, which is what the passkey signs. */
  line: string;
  decision: "allow" | "ask" | "never";
  /** `secretary` or the id of another AI. */
  who: string | null;
  calls_itself: string | null;
  /** The characters in it, or in what the places are called, that nobody
   * sees. */
  unseen: string[];
  account: string;
  service: string | null;
  action: string;
  to: string[];
  /** What the file calls the places beside their ids. */
  called: string | null;
  /** Whether it holds only where nobody knows what is acted on. */
  for_unknown: boolean;
  per_day: number | null;
  until: string | null;
  over: boolean;
  /** Whether the account has no action of this name. */
  lost: boolean;
}

/** What passes until a task ends. */
export interface Granted {
  id: string;
  granted: number;
  task: number;
  account: string;
  service: string | null;
  action: string;
  to: { id: string; name: string }[];
  per_day: number;
}

export interface Rules {
  passkey: boolean;
  /** Why nothing goes out until the file is mended. */
  stops: string | null;
  rules: Rule[];
  granted: Granted[];
  policy: { text: string; html: string | null } | null;
}

const ANY = "*";

export const ways: Record<
  Rule["decision"],
  { mark: Mark; name: () => string }
> = {
  allow: { mark: "ok", name: () => t("Not asked about", "聞かない") },
  ask: { mark: "you", name: () => t("Asked about", "聞く") },
  never: { mark: "off", name: () => t("Forbidden", "させない") },
};

/** What a rule is about, in the words of an action. */
export function aboutWords(one: {
  account: string;
  service: string | null;
  action: string;
  targets: string[];
}): string {
  const isAny = one.account === ANY;
  const account = isAny ? t("any account", "どのアカウントでも") : one.account;
  if (one.action !== ANY)
    return callTitle({
      service: one.service ?? "",
      account,
      tool: one.action,
      targets: one.targets,
    });
  const all = t(
    `Anything at ${account}`,
    isAny ? "すべてのアカウントの操作すべて" : `${account} の操作すべて`,
  );
  const to = one.targets.join(t(", ", "、"));
  return to ? t(`${all}: ${to}`, `${all}：${to}`) : all;
}

export const ruleTitle = (rule: Rule) =>
  aboutWords({ ...rule, targets: rule.called ? [rule.called] : rule.to });

export const grantedTitle = (one: Granted) =>
  aboutWords({ ...one, targets: one.to.map(({ name }) => name) });

/** Whom it is for. Without a name in it, that goes by what it decides. */
export function whoWords(rule: Rule): string {
  if (rule.who === "secretary") return t("Your secretary", "秘書");
  if (rule.who)
    return rule.calls_itself
      ? t(
          `The AI that calls itself “${rule.calls_itself}” (${rule.who})`,
          `「${rule.calls_itself}」と名乗る AI（${rule.who}）`,
        )
      : t(`The AI ${rule.who}`, `ほかの AI（${rule.who}）`);
  return {
    allow: t("Your secretary", "秘書"),
    ask: t("Your secretary and other AIs", "秘書とほかの AI"),
    never: t("Everybody", "秘書とほかの AI のすべて"),
  }[rule.decision];
}

export const whereWords = (rule: Rule) =>
  rule.for_unknown
    ? t(
        "Only where nobody knows what it acts on",
        "何に対して行うか、わからないときだけ",
      )
    : rule.to.length
      ? [rule.to.join(t(", ", "、")), rule.called && `(${rule.called})`]
          .filter(Boolean)
          .join(" ")
      : t("Anywhere", "どこでも");

/** What holds once it is taken back. */
export const withoutWords = (rule: Rule) =>
  ({
    allow: t("You are asked about it again.", "次から、また聞きます。"),
    ask: t(
      "It can pass unasked where you plainly asked for it yourself.",
      "あなたが頼んだと読み取れるときは、聞かずに進むようになります。",
    ),
    never: t(
      "It is not forbidden any more, and is asked about like anything else.",
      "止めるのをやめます。ほかの操作と同じように、聞いたり進めたりします。",
    ),
  })[rule.decision];

/** The rules as the list shows them, with what needs the person first. */
export function groupRules(rules: Rule[]) {
  const of = (has: (rule: Rule) => boolean) => rules.filter(has);
  const holds = (rule: Rule) => !rule.over && !rule.lost;
  return [
    {
      name: t("To mend", "直すもの"),
      of: of((rule) => rule.lost && !rule.over),
    },
    ...(["allow", "ask", "never"] as const).map((way) => ({
      name: ways[way].name(),
      of: of((rule) => holds(rule) && rule.decision === way),
    })),
    { name: t("Over", "期限が切れたもの"), of: of((rule) => rule.over) },
  ].filter((group) => group.of.length);
}
