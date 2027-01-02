import { expect, test } from "bun:test";
import type { Call, Item, Noted, OneTask, Task } from "../src/records.ts";
import { onDay, story } from "./story.ts";

const task = (id: number) => ({ id, ref: `${id}:1`, title: "x" }) as Task;

test("the story of a day goes from its first line to what is still in work", () => {
  const day = new Date("2027-01-02T12:00:00");
  const at = (hour: number, date = 2) =>
    new Date(2027, 0, date, hour).toISOString();
  const noted = (hour: number, event: string, date = 2) =>
    ({ at: at(hour, date), event, by: "x", text: "y" }) as Noted;
  const { lines, earlier } = story(
    {
      task: task(7) as Task,
      log: [
        noted(11, "ask"),
        noted(9, "comment"),
        noted(8, "edit"),
        noted(7, "add", 1),
      ],
      errands: [{ errand: 1, state: "running", updated: at(8) }],
    } as OneTask,
    [
      { n: 5, task: 7, at: at(8) } as Item,
      { n: 6, task: 8, at: at(8) } as Item,
    ],
    [{ call: "g1", task: 7, at: at(10) } as Call],
    day,
  );
  expect(lines.map(({ kind }) => kind)).toEqual([
    "arrived",
    "noted",
    "call",
    "errand",
  ]);
  expect(earlier).toBe(1);
});

test("words that stand beside a question are not told twice", () => {
  const day = new Date(2027, 0, 2, 12);
  const at = new Date(2027, 0, 2, 9).toISOString();
  const of = {
    task: task(7),
    log: [
      { at, event: "add", by: "person", text: "Tell them" } as Noted,
      { at, event: "comment", by: "秘書", text: "Written" } as Noted,
    ],
    errands: [] as OneTask["errands"],
  } as OneTask;
  expect(story(of, [], [], day).lines).toHaveLength(2);
  expect(story(of, [], [], day, { quoted: [at] }).lines).toHaveLength(1);
});

test("of a report it tells what came after the one before it, up to itself", () => {
  const at = (hour: number) => new Date(2027, 0, 2, hour);
  const noted = (hour: number) =>
    ({ at: at(hour).toISOString(), event: "comment", by: "x" }) as Noted;
  const of = {
    task: task(7),
    log: [18, 15, 12, 8].map(noted),
    errands: [] as OneTask["errands"],
  } as OneTask;
  const told = story(of, [], [], at(15), { since: at(12) });
  expect(told.lines.map((line) => line.at)).toEqual([at(15).toISOString()]);
  expect(told.earlier).toBe(2);
});

test("what happened in one second is told in its order", () => {
  const at = new Date(2027, 0, 2, 9).toISOString();
  const noted = (event: string) => ({ at, event, by: "x" }) as Noted;
  // The server tells the latest first.
  const of = {
    task: task(7),
    log: [noted("done"), noted("add")],
    errands: [] as OneTask["errands"],
  } as OneTask;
  const { lines } = story(of, [], [], new Date(2027, 0, 2, 12));
  const events = lines.map((line) => line.kind === "noted" && line.noted.event);
  expect(events).toEqual(["add", "done"]);
});

test("a day is that of the clock of the person", () => {
  const day = new Date(2027, 0, 2, 23);
  expect(onDay(new Date(2027, 0, 2, 0, 1).toISOString(), day)).toBe(true);
  expect(onDay(new Date(2027, 0, 1, 23, 59).toISOString(), day)).toBe(false);
});
