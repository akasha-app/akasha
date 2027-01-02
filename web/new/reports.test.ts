import { expect, test } from "bun:test";
import {
  type Brief,
  briefName,
  byReason,
  dailyOf,
  failedIn,
  hourWords,
  latestOf,
  neighbours,
  sourcesOf,
  whyNoWords,
  wordsOf,
} from "./reports.ts";

const at = (hour: number) => new Date(2027, 0, 2, hour, 5).toISOString();
const brief = (over: Partial<Brief> = {}): Brief => ({
  id: 2,
  kind: "report",
  planned: at(12),
  since: at(7),
  at: at(12),
  waits: [],
  carried: [],
  by: "records",
  passages: [],
  unwritten: null,
  plan: null,
  read: false,
  ...over,
});
const task = (id: number) => ({ kind: "task", id });

test("a report is called by its hour and a day report is not", () => {
  expect([2, 8, 12, 18, 21].map((hour) => hourWords(at(hour)))).toEqual([
    "night",
    "morning",
    "noon",
    "evening",
    "night",
  ]);
  expect(briefName(brief())).toBe("Report of the noon");
  expect(briefName(brief({ kind: "daily" }))).toBe("Day report");
});

test("the day report of a day is the last one of it, in whatever order", () => {
  const [early, late] = [13, 21].map((hour) =>
    brief({ id: hour, kind: "daily", planned: at(hour), at: at(hour) }),
  ) as [Brief, Brief];
  const day = new Date(2027, 0, 2, 23);
  expect(dailyOf([brief(), early, late], day)?.id).toBe(21);
  expect(dailyOf([late, early], day)?.id).toBe(21);
  expect(dailyOf([early], new Date(2027, 0, 1))).toBeUndefined();
});

test("all that is said is one text, and rests on each record once", () => {
  const passages = [
    { text: "One.", html: "<p>One.</p>", from: [task(1), task(2)] },
    { text: "Two.", html: "<p>Two.</p>", from: [task(2)] },
  ];
  expect(wordsOf({ passages })).toEqual({
    text: "One.\n\nTwo.",
    html: "<p>One.</p>\n<p>Two.</p>",
  });
  expect(sourcesOf({ passages })).toEqual([task(1), task(2)]);
});

test("where the secretary says nothing the page tells why", () => {
  const said = { text: "x", html: null, from: [task(1)] };
  expect(whyNoWords(brief({ passages: [said] }))).toBeUndefined();
  const why = (unwritten: string | null) => whyNoWords(brief({ unwritten }));
  expect(why("to_come")).toContain("still to write");
  expect(why("signed_out")).toContain("login");
  expect(why("another_reason")).toContain("another_reason");
  expect(why(null)).toContain("nothing to add");
});

test("a report leads to the reports beside it, and to none of another kind", () => {
  const reports = [7, 12, 18].map((hour) => brief({ id: hour, at: at(hour) }));
  const [first, noon, last] = reports as [Brief, Brief, Brief];
  const all = [last, brief({ id: 1, kind: "daily", at: at(13) }), noon, first];
  const ids = (of: Brief) => {
    const { before, after } = neighbours(all, of);
    return [before?.id, after?.id];
  };
  expect([first, noon, last].map(ids)).toEqual([
    [undefined, 12],
    [7, 18],
    [12, undefined],
  ]);
  expect(neighbours(all, brief({ id: 99 }))).toEqual({});
});

test("a run that failed is told of in the report of the time it ended in", () => {
  const ended = (hour: number, outcome = "failed") => ({
    run: hour,
    for: "task" as const,
    started: at(7),
    ended: at(hour),
    outcome,
  });
  const { ended: _, ...under } = ended(1);
  const runs = [ended(7), ended(12), ended(13), ended(10, "finished"), under];
  const told = failedIn(runs, new Date(at(12)));
  expect(told.map(({ run }) => run)).toEqual([7, 12]);
});

test("the latest of a kind is the last one written", () => {
  const noon = brief({ id: 1 });
  const evening = brief({ id: 2, at: at(18) });
  expect(latestOf([noon, evening], "report")?.id).toBe(2);
  expect(latestOf([noon], "daily")).toBeUndefined();
});

test("what waits for the same reason is told of in one line", () => {
  const one = (task: number, why: string, until?: string) => ({
    task,
    why,
    until,
  });
  const lines = byReason([
    one(1, "per_day", at(20)),
    one(2, "running"),
    one(3, "per_day", at(20)),
    one(4, "per_day", at(21)),
  ]);
  expect(lines.map((line) => line.map(({ task }) => task))).toEqual([
    [1, 3],
    [2],
    [4],
  ]);
});
