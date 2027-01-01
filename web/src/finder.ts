import { type Accounts, standing } from "./accounts.ts";
import { type Ais, aiName } from "./ais.ts";
import { type Desk, waiting, waitLine, waitTitle } from "./desk.ts";
import { t } from "./language.ts";
import { runTitle } from "./now.ts";
import { serviceName } from "./offers.ts";
import {
  type Call,
  callTitle,
  type Item,
  itemTitle,
  type Runs,
  type Task,
} from "./records.ts";
import { type Rules, ruleTitle } from "./rules.ts";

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
}

/** What the pages were told. What could not be read is left out. */
export interface Findable {
  desk?: Desk;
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
    ...[...waits.asks, ...waits.reads].map((wait) => ({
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
      words: joined(task.why, task.next, task.question),
    })),
    ...(runs?.runs ?? []).map((run) => ({
      to: `/journal/${run.run}`,
      icon: "runs",
      kind: t("Run", "実行"),
      name: runTitle(runs as Runs, run),
      number: String(run.run),
    })),
    ...(told.items?.items ?? []).map((item) => ({
      to: `/inbox/${item.n}`,
      icon: "arrived",
      kind: t("Arrived", "届いたもの"),
      name: itemTitle(item),
      number: String(item.n),
      words: joined(item.who, item.place, item.text),
    })),
    ...(told.calls?.calls ?? []).map((call) => ({
      to: `/sent/${call.call}`,
      icon: "sent",
      kind: t("Sent", "送信"),
      name: callTitle(call),
      number: call.call,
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

const plain = (words: string) => words.normalize("NFKC").toLowerCase();

/** Those that hold every word. What is called by a number that was written
 * comes first, since a number names one thing. */
export function search(words: string, all: Thing[]): Thing[] {
  const wanted = plain(words).split(/\s+/).filter(Boolean);
  const found = all.filter((thing) => {
    const { kind, number, name, words } = thing;
    const held = plain(joined(kind, number, name, words));
    return wanted.every((word) => held.includes(word));
  });
  const isNamed = ({ number }: Thing) =>
    number !== undefined && wanted.includes(number);
  return [
    ...found.filter(isNamed),
    ...found.filter((thing) => !isNamed(thing)),
  ].slice(0, SHOWN);
}
