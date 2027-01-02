import { type Desk, type Wait, waiting, waitTitle } from "../src/desk.ts";
import { t } from "../src/language.ts";
import type { Brief } from "./reports.ts";

// The report tells by matter, not by kind: all that is asked about one task
// stands where that task is told of.

export interface Matter {
  key: string;
  task: number | null;
  title: string;
  /** What is asked, by names that hold while parts of it are settled. */
  asks: string[];
}

/** An address names a group of actions by the first of them, which can be
 * settled before the others. */
export function askKey(wait: Wait): string {
  const [first] = wait.kind === "act" ? wait.actions : [];
  if (!first) return wait.id;
  const { caller, subject, unseen, id } = first;
  return ["act", caller.id ?? caller.is, subject, unseen.length ? id : ""]
    .filter(Boolean)
    .join("-");
}

/** What the reports call what is asked. */
export function namesOf(wait: Wait): string[] {
  switch (wait.kind) {
    case "act":
      return wait.actions.map((action) => action.wait);
    case "crew":
      return [wait.question.wait];
    case "signin":
      return [wait.account.wait];
    case "question":
      return [wait.task.wait];
    case "report":
      return [`report:${wait.report.id}`];
    default:
      return [];
  }
}

const unversioned = (wait: string) => wait.replace(/^(action:.*)@\d+$/, "$1");
/** Whether two names are of one thing. That of an action changes with it, and
 * the desk and the reports are read one after the other. */
const isSame = (one: string, other: string) =>
  unversioned(one) === unversioned(other);

export const isAmong = (wait: Wait, named: string[]) =>
  namesOf(wait).some((name) => named.some((one) => isSame(one, name)));

/** What a report calls it, which asked about it in the words it had then. */
export const nameIn = (wait: Wait, named: string[]) =>
  named.find((one) => isAmong(wait, [one]));

/** Where something that waits is asked about. */
export type Place = "urgent" | "brief" | "next";

export function placeOf(
  wait: Wait,
  of: { urgent: { waits: { wait: string }[] }; later: { wait: string }[] },
  brief: Pick<Brief, "waits" | "carried"> | undefined,
): Place {
  if (
    isAmong(
      wait,
      of.urgent.waits.map((one) => one.wait),
    )
  )
    return "urgent";
  // The person put off the text they read, and has not read a changed one.
  const putOff = new Set(of.later.map((one) => one.wait));
  const names = namesOf(wait);
  if (names.length && names.every((name) => putOff.has(name))) return "next";
  return brief && isAmong(wait, [...brief.waits, ...brief.carried])
    ? "brief"
    : "next";
}

/** Whether a report asked all of it before, in the words it has now. */
export function carries({ carried }: Pick<Brief, "carried">, wait: Wait) {
  const names = namesOf(wait);
  return names.length > 0 && names.every((name) => carried.includes(name));
}

export function taskOf(wait: Wait): number | null {
  switch (wait.kind) {
    case "act":
      return wait.actions[0]?.task ?? null;
    case "question":
      return wait.task.id;
    case "crew":
      return wait.question.task;
    case "report":
      return wait.report.task;
    default:
      return null;
  }
}

function titleOf(desk: Desk, wait: Wait, task: number | null): string {
  const [first] = wait.kind === "act" ? wait.actions : [];
  if (first?.caller.is === "ai")
    return t(
      `Another AI asks: “${first.caller.name}”`,
      `ほかの AI「${first.caller.name}」からの頼み`,
    );
  return (task !== null && desk.tasks[task]) || waitTitle(desk, wait);
}

/** What the person is asked. How a task ended is told of with the task, and
 * here only where it cannot wait to be read. */
export function asksOf(desk: Desk, urgent: { wait: string }[] = []): Wait[] {
  const { asks, reads } = waiting(desk);
  const named = urgent.map(({ wait }) => wait);
  return [
    ...asks,
    ...reads.filter((wait) => wait.kind === "report" && isAmong(wait, named)),
  ];
}

/** That something the person decides by was changed, which is for them to know
 * of before all else. */
export const newsOf = (desk: Desk): Wait[] =>
  waiting(desk).reads.filter(({ kind }) => kind === "news");

/** What is over first comes first, in the order in which it is told of. */
export function byUrgency(waits: Wait[], urgent: { wait: string }[]): Wait[] {
  const at = (wait: Wait) => {
    const first = urgent.findIndex((one) => isAmong(wait, [one.wait]));
    return first < 0 ? urgent.length : first;
  };
  return waits.toSorted((one, other) => at(one) - at(other));
}

export function gather(desk: Desk, waits: Wait[]): Matter[] {
  const matters = new Map<string, Matter>();
  for (const wait of waits) {
    const task = taskOf(wait);
    const ask = askKey(wait);
    const key = task === null ? ask : `task-${task}`;
    const had = matters.get(key);
    if (had) had.asks.push(ask);
    else
      matters.set(key, {
        key,
        task,
        title: titleOf(desk, wait, task),
        asks: [ask],
      });
  }
  return [...matters.values()];
}

/** Each thing by itself, in the order in which it is over. */
export const apart = (desk: Desk, waits: Wait[]): Matter[] =>
  waits.flatMap((wait) =>
    gather(desk, [wait]).map((one) => ({ ...one, key: askKey(wait) })),
  );

const join = (had: string[], more: string[]) => [...new Set([...had, ...more])];

/** The matters as the person began to read them. Nothing leaves the page under
 * their eyes, but for what is asked in another place by now. What is new comes
 * after them. */
export function hold(
  had: Matter[],
  now: Matter[],
  elsewhere: string[] = [],
): Matter[] {
  const kept = had.flatMap((one) => {
    const same = now.find(({ key }) => key === one.key);
    const asks = join(one.asks, same?.asks ?? []).filter(
      (ask) => !elsewhere.includes(ask),
    );
    return asks.length ? [{ ...one, asks }] : [];
  });
  return [
    ...kept,
    ...now.filter(({ key }) => !had.some((one) => one.key === key)),
  ];
}
