import { type Accounts, standing } from "../src/accounts.ts";
import { type Ais, aiName } from "../src/ais.ts";
import { type Desk, waiting, waitLine, waitTitle } from "../src/desk.ts";
import { t } from "../src/language.ts";
import { matcher } from "../src/match.ts";
import { runTitle } from "../src/now.ts";
import { serviceName } from "../src/offers.ts";
import {
  type Call,
  callTitle,
  type Item,
  itemTitle,
  type Runs,
  type Task,
} from "../src/records.ts";
import { type Rules, ruleTitle } from "../src/rules.ts";
import { byUrgency } from "./matters.ts";
import type { Briefs } from "./reports.ts";

/** Something one can go to. */
export interface Thing {
  to: string;
  icon: string;
  kind: string;
  name: string;
  /** What it is called by where it has a number. */
  number?: string;
  /** What else it is found by. */
  words?: string;
  at?: string;
}

/** What one can look through by itself. The rest is found among all. */
export const PARTS = ["tasks", "inbox", "journal", "sent"] as const;
export type Part = (typeof PARTS)[number];
export const partOf = ({ to }: Thing): Part | undefined =>
  PARTS.find((part) => to.startsWith(`/${part}/`));

/** What the pages were told. What could not be read is left out. */
export interface Findable {
  desk?: Desk;
  briefs?: Briefs;
  tasks?: { tasks: Task[] };
  closed?: { tasks: Task[] };
  runs?: Runs;
  items?: { items: Item[] };
  calls?: { calls: Call[] };
  rules?: Rules;
  accounts?: Accounts;
  ais?: Ais;
}

const joined = (...words: (string | null | undefined)[]) =>
  words.filter(Boolean).join(" ");

export function things(told: Findable): Thing[] {
  const { desk, runs } = told;
  const waits = desk ? waiting(desk) : { asks: [], reads: [] };
  const tasks = [...(told.tasks?.tasks ?? []), ...(told.closed?.tasks ?? [])];
  return [
    ...byUrgency(
      [...waits.asks, ...waits.reads],
      told.briefs?.urgent.waits ?? [],
    ).map((wait) => ({
      to: `/wait/${wait.id}`,
      icon: "wait",
      kind: t("Waits for you", "待っている"),
      name: waitTitle(desk as Desk, wait),
      words: waitLine(desk as Desk, wait),
    })),
    ...tasks.map((task) => ({
      to: `/tasks/${task.id}`,
      icon: "tasks",
      kind: t("Task", "仕事"),
      name: task.title,
      number: String(task.id),
      at: task.updated,
      words: joined(task.why, task.next, task.question),
    })),
    ...(runs?.runs ?? []).map((run) => ({
      to: `/journal/${run.run}`,
      icon: "runs",
      kind: t("Run", "実行"),
      name: runTitle(runs as Runs, run),
      number: String(run.run),
      at: run.started,
    })),
    ...(told.items?.items ?? []).map((item) => ({
      to: `/inbox/${item.n}`,
      icon: "arrived",
      kind: t("Arrived", "届いたもの"),
      name: itemTitle(item),
      number: String(item.n),
      at: item.at,
      words: joined(item.who, item.place, item.text),
    })),
    ...(told.calls?.calls ?? []).map((call) => ({
      to: `/sent/${call.call}`,
      icon: "sent",
      kind: t("Sent", "送信"),
      name: callTitle(call),
      number: call.call,
      at: call.at,
      words: joined(call.summary, call.text),
    })),
    ...(told.accounts?.accounts ?? []).map((account) => ({
      to: `/accounts/${account.id}`,
      icon: "services",
      kind: serviceName(account.service),
      name: `${account.name} · ${standing(account).words}`,
    })),
    ...(told.rules?.rules ?? []).map((rule) => ({
      to: `/rules/${rule.id}`,
      icon: "rules",
      kind: t("Rule", "決めごと"),
      name: ruleTitle(rule),
    })),
    ...(told.ais?.ais ?? []).map((ai) => ({
      to: `/ais/${ai.id}`,
      icon: "ais",
      kind: t("Other AI", "ほかの AI"),
      name: aiName(ai),
    })),
  ];
}

/** How many are shown. Who sees more than that writes another word. */
const SHOWN = 12;
/** Of one kind alone. */
const OF_ONE = 50;

const finds = (words: string) => {
  const holds = matcher(words);
  return ({ kind, number, name, words: more }: Thing) =>
    holds(joined(kind, number, name, more));
};

/** Those that hold every word. What is called by a number that was written
 * comes first, since a number names one thing. */
export function search(words: string, all: Thing[], part?: Part): Thing[] {
  const wanted = words.normalize("NFKC").split(/\s+/).filter(Boolean);
  const isFound = finds(words);
  const found = all.filter(
    (thing) => (!part || partOf(thing) === part) && isFound(thing),
  );
  const isNamed = ({ number }: Thing) =>
    number !== undefined && wanted.includes(number);
  return [
    ...found.filter(isNamed),
    ...found.filter((thing) => !isNamed(thing)),
  ].slice(0, part ? OF_ONE : SHOWN);
}

/** How many of each kind hold the words. */
export const counts = (words: string, all: Thing[]) => {
  const found = all.filter(finds(words)).map(partOf);
  return Object.fromEntries(
    PARTS.map((part) => [part, found.filter((one) => one === part).length]),
  ) as Record<Part, number>;
};

/** What a person looks at one by one and comes back to. */
const LOOKED_AT = [...PARTS, "accounts", "rules", "ais"];
/** More are kept than are shown, as some are gone by then. */
const KEPT = 12;

/** The addresses of what was seen, the last first. */
export function seenAfter(had: string[], to: string): string[] {
  const [, kind = "", one] = to.split("/");
  if (!one || !LOOKED_AT.includes(kind)) return had;
  return [to, ...had.filter((other) => other !== to)].slice(0, KEPT);
}

const WAITS = 3;
const SEEN = 5;

/** What is there before a word is written. */
export function offered(all: Thing[], seen: string[], here: string) {
  const waits = all.filter(({ to }) => to.startsWith("/wait/"));
  return {
    waiting: waits.length,
    waits: waits.slice(0, WAITS),
    seen: seen
      .filter((to) => to !== here)
      .flatMap((to) => all.find((thing) => thing.to === to) ?? [])
      .slice(0, SEEN),
  };
}

/** So much is shown before the word that was found. */
const LEAD = 12;

/** The words around what was written, where the name does not hold it. */
export function around(words: string, thing: Thing): string | undefined {
  const [wanted] = words
    .normalize("NFKC")
    .toLowerCase()
    .split(/\s+/)
    .filter(
      (one) => one && !thing.name.normalize("NFKC").toLowerCase().includes(one),
    );
  const text = thing.words?.normalize("NFKC").replace(/\s+/g, " ");
  const at = wanted ? (text?.toLowerCase().indexOf(wanted) ?? -1) : -1;
  if (!text || at < 0) return undefined;
  const from = Math.max(0, at - LEAD);
  return (from ? "…" : "") + text.slice(from);
}
