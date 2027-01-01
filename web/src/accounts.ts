import { t } from "./language.ts";
import { matcher } from "./match.ts";
import type { Offer } from "./offers.ts";
import type { Mark } from "./ui.tsx";

export type Decision = "allow" | "ask" | "never";

export interface Tool {
  name: string;
  title: string | null;
  description: string | null;
  /** What Gate knows. Nothing where it knows too little of the service. */
  reads_only: boolean | null;
  /** What the service says of it, which nobody checked. */
  claims_reads: boolean | null;
  /** Whether a rule can name the place it acts on. */
  knows_target: boolean;
  target: string | null;
  /** Those that can name the place, where the person can say which does. */
  arguments: string[] | null;
  /** What the rule about this tool alone says. */
  rule: Decision | null;
  per_day: number | null;
  /** What other rules can say of it, such as those for one place. */
  other_rules: Decision | null;
}

export interface Account {
  id: string;
  name: string;
  service: string;
  signed_in: {
    workspace: string | null;
    app: string | null;
    person: string | null;
  };
  listening: boolean;
  tells_news: boolean;
  trouble: string | null;
  in_doubt: boolean;
  /** Whether the person has to sign in to it again. */
  signed_out: boolean;
  address: string | null;
  can_sign_in_again: boolean;
  takes_keys: boolean;
  trusts_claims: boolean;
  /** Nothing where they cannot be read at the moment. */
  tools: Tool[] | null;
}

export interface Accounts {
  has_gate: boolean;
  /** Whether the key to the accounts is kept in the keychain. */
  keychain: boolean;
  passkey: boolean;
  /** The address of the page, where this is another one. */
  elsewhere: string | null;
  site: string;
  /** Whether the file with the rules is understood. */
  rules_read: boolean;
  accounts: Account[];
  /** Nothing while Gate does not run. */
  offers: Offer[] | null;
}

interface Standing {
  mark: Mark;
  words: string;
  /** What it means, where something is wrong. */
  more?: string;
}

export function standing(account: Account): Standing {
  if (account.signed_out || account.trouble === "sign_in_ended")
    return {
      mark: "you",
      words: t("Signed out", "ログインが切れた"),
      more: account.tells_news
        ? t(
            "Its sign-in has ended, so nothing goes there and nothing arrives. It stays the same account, with its history and your rules, and Gate then looks for what happened meanwhile.",
            "ログインの期限が切れたので、何も送れず、何も届きません。これまでの記録も決めごともそのままです。止まっていた分は、ログインのあとで Gate が探しに行きます。",
          )
        : t(
            "Its sign-in has ended, so nothing goes there. It stays the same account, with its history and your rules.",
            "ログインの期限が切れたので、使えません。これまでの記録も決めごともそのままです。",
          ),
    };
  if (account.trouble === "keys_missing")
    return {
      mark: "bad",
      words: t("Its keys are missing", "鍵がない"),
      more: t(
        "Gate does not have its keys any more, so nothing goes there and nothing arrives.",
        "Gate に鍵がないので、何も送れず、何も届きません。",
      ),
    };
  if (account.trouble === "service_unsupported")
    return {
      mark: "bad",
      words: t("Not known here", "使えない"),
      more: t(
        "This version of Akasha does not know the service.",
        "この版の Akasha は、このサービスを知りません。",
      ),
    };
  if (account.trouble)
    return {
      mark: "bad",
      words: t("Out of order", "動いていない"),
      more: t(
        `It is out of order: \`${account.trouble}\``,
        `動いていません。理由のコード：\`${account.trouble}\``,
      ),
    };
  if (account.in_doubt)
    return {
      mark: "later",
      words: t("Nothing arrives now", "いまは届かない"),
      more: t(
        "What happens there does not arrive at the moment.",
        "サービスで起きたことが、いまは届いていません。",
      ),
    };
  return { mark: "ok", words: t("Connected", "つながっている") };
}

export const isOnlyClaimed = (tool: Tool) =>
  tool.reads_only === null && tool.claims_reads === true;

/** The tools by what is known of them. */
export function groupTools(tools: Tool[]) {
  return {
    reads: tools.filter((tool) => tool.reads_only === true),
    claimed: tools.filter(isOnlyClaimed),
    others: tools.filter(
      (tool) => tool.reads_only !== true && !isOnlyClaimed(tool),
    ),
  };
}

/** More than these are a long list, which stands folded and can be searched. */
const MANY = 12;

export const areMany = (tools: Tool[]) => tools.length > MANY;

/** The tools that hold every word in their name or title. The words of a name
 * can also be written apart. */
export function findTools(tools: Tool[], words: string): Tool[] {
  const holds = matcher(words);
  return tools.filter(({ name, title }) =>
    holds(`${name} ${name.replaceAll(/[_.-]/g, " ")} ${title ?? ""}`),
  );
}

/** What the person can choose for a tool. `usual` leaves it to whatever else
 * holds. */
export type How = Decision | "usual";

export const howNames: Record<How, () => string> = {
  usual: () => t("As usual", "おまかせ"),
  allow: () => t("Do not ask", "聞かない"),
  ask: () => t("Ask", "聞く"),
  never: () => t("Never", "させない"),
};

/** A rule that lets a tool pass has to name the place wherever it can. */
export const hows = (tool: Tool): How[] =>
  tool.knows_target && tool.rule !== "allow"
    ? ["usual", "ask", "never"]
    : ["usual", "allow", "ask", "never"];

/** What happens with the tool as it is settled now. */
export function toolLine(account: Account, tool: Tool): string {
  if (tool.rule === "allow")
    return t(
      `Passes up to ${tool.per_day} times a day`,
      `1日${tool.per_day}回まで、聞かずに通す`,
    );
  if (tool.rule === "ask") return t("Asked about each time", "毎回聞く");
  if (tool.rule === "never") return t("Never happens", "何があってもさせない");
  if (tool.other_rules)
    return t("Goes by your other rules", "ほかの決めごとに従う");
  const passes =
    tool.reads_only || (account.trusts_claims && isOnlyClaimed(tool));
  if (passes) return t("Passes, since it only reads", "読むだけなので、通す");
  return tool.reads_only === null
    ? t("Asked about each time", "毎回聞く")
    : t("Passes where you asked for it", "あなたが頼んだことなら通す");
}

/** What is sent to settle a tool, and what the passkey signs. */
export function toSettle(
  account: string,
  tool: string,
  how: How,
  perDay?: number,
) {
  const many = how === "allow" ? String(perDay) : "";
  return {
    fields: [
      ["account", account],
      ["tool", tool],
      ["how", how],
      ["per_day", many],
    ] as [string, string][],
    purpose: `/accounts/tool ${account} ${how} ${many} ${tool}`,
  };
}

/** The tools of which the person can say where they act. */
export const describable = (tools: Tool[]) =>
  tools.filter((tool) => !isOnlyClaimed(tool) && tool.arguments?.length);

/** What is sent to say where the tools act, and what the passkey signs. */
export function toDescribe(account: string, said: [string, string][]) {
  const targets = said.map(([tool, name]) => (name ? `${tool} ${name}` : tool));
  return {
    fields: [
      ["account", account],
      ...targets.map((one) => ["target", one]),
    ] as [string, string][],
    purpose: `/accounts/describe ${account} ${JSON.stringify(targets)}`,
  };
}
