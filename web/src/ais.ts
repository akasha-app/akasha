import { t } from "./language.ts";

export interface Tool {
  /** The account and the name, as a form carries them. */
  id: string;
  name: string;
  /** Nothing where Gate does not know. */
  reads_only: boolean | null;
  /** What the service says of it, which nobody checked. */
  claims_reads: boolean | null;
}

export interface Account {
  id: string;
  name: string;
  service: string;
  tools: Tool[];
}

/** What can be shown, and whether that can be decided from here. */
export interface ToShow {
  has_gate: boolean;
  passkey: boolean;
  /** The address of the page, where this is another one. */
  elsewhere: string | null;
  /** What an AI is given to find Gate. */
  address: string;
  accounts: Account[];
}

/** What an AI says of itself. */
interface Says {
  calls_itself: string | null;
  /** The characters in its name that nobody sees. */
  unseen: string[];
  redirect: string;
  /** Whether that is on the computer of the browser. */
  is_here: boolean;
  until: string;
}

export interface Ai extends Says {
  id: string;
  let_in: string;
  ended: string | null;
  tools: string[];
}

export interface Ais extends ToShow {
  ais: Ai[];
}

export interface Asked extends ToShow {
  asks: Says & { id: string };
}

export const aiName = (ai: { calls_itself: string | null }) =>
  ai.calls_itself ?? t("An AI without a name", "名乗らない AI");

/** The tools of an account, those that change nothing apart. */
export const groupTools = ({ tools }: Account) =>
  [
    {
      name: t("Only reads", "読むだけ"),
      tools: tools.filter((tool) => tool.reads_only === true),
    },
    {
      name: t("Does something", "何かをする"),
      tools: tools.filter((tool) => tool.reads_only !== true),
    },
  ].filter((group) => group.tools.length);

/** Those an AI is shown although nobody offers them now. */
export function gone(accounts: Account[], shown: string[]): string[] {
  const there = new Set(
    accounts.flatMap(({ tools }) => tools.map(({ id }) => id)),
  );
  return shown.filter((id) => !there.has(id));
}

/** A tool as it is told outside of its account. */
export function toolWords(accounts: Account[], id: string): string {
  const at = id.indexOf("/");
  const account = accounts.find((one) => one.id === id.slice(0, at));
  return `${id.slice(at + 1)} (${account?.name ?? id.slice(0, at)})`;
}

/** What is different once `marked` takes the place of `shown`. */
export const change = (shown: string[], marked: string[]) => ({
  more: marked.filter((id) => !shown.includes(id)),
  less: shown.filter((id) => !marked.includes(id)),
});
