import type { Call, Errand, Item, Noted, OneTask } from "../src/records.ts";

// What happened to one matter on a day.

export type Line =
  | { kind: "arrived"; at: string; item: Item }
  | { kind: "noted"; at: string; noted: Noted }
  | { kind: "call"; at: string; call: Call }
  | { kind: "errand"; at: string; errand: Errand };

/** Whether it was on that day, by the clock of the person. */
export const onDay = (at: string, day: Date) =>
  new Date(at).toDateString() === day.toDateString();

/** What is told elsewhere in the report, or says nothing by itself. */
const UNTOLD = new Set(["ask", "edit", "read", "told", "release"]);
/** How much of the days before stands for a day on which nothing happened. */
const LAST = 2;

export interface Told {
  since?: Date;
  /** When the person said what is quoted beside a question. */
  quoted?: string[];
}

export function story(
  of: OneTask,
  items: Item[],
  calls: Call[],
  /** Up to when it is told, and since when. Without that, it is told of the day
   * alone. */
  until: Date,
  { since, quoted = [] }: Told = {},
): { lines: Line[]; earlier: number } {
  const { id } = of.task;
  const isOver = (line: Line) =>
    line.kind !== "errand" || line.errand.state === "ended";
  const all = [
    ...items
      .filter(({ task }) => task === id)
      .map((item): Line => ({ kind: "arrived", at: item.at, item })),
    // It is told the latest first, and much can happen in one second.
    ...of.log
      .toReversed()
      .filter(({ event, text, by, at }) =>
        event === "hold"
          ? text
          : !UNTOLD.has(event) && !(by === "person" && quoted.includes(at)),
      )
      .map((noted): Line => ({ kind: "noted", at: noted.at, noted })),
    ...calls
      .filter(({ task, state }) => task === id && state !== "waiting")
      .map((call): Line => ({ kind: "call", at: call.at, call })),
    ...of.errands.map(
      (errand): Line => ({ kind: "errand", at: errand.updated, errand }),
    ),
  ]
    // A report told of a part of the day.
    .filter(({ at }) => new Date(at) <= until)
    .sort(
      (a, b) =>
        Number(isOver(b)) - Number(isOver(a)) ||
        Date.parse(a.at) - Date.parse(b.at),
    );
  const isThen = ({ at }: Line) =>
    since ? new Date(at) > since : onDay(at, until);
  const before = all.filter((line) => isOver(line) && !isThen(line));
  const lines = all.filter((line) => !isOver(line) || isThen(line));
  return lines.length
    ? { lines, earlier: before.length }
    : {
        lines: before.slice(-LAST),
        earlier: Math.max(0, before.length - LAST),
      };
}
