import { expect, test } from "bun:test";
import type { Desk } from "./desk.ts";
import { search, things } from "./finder.ts";
import type { Item, Runs, Task } from "./records.ts";

const task = (id: number, title: string, state: Task["state"] = "due") =>
  ({ id, title, state, ref: `${id}@1` }) as Task;
const names = (words: string, of: { name: string }[]) =>
  search(words, of as never).map(({ name }) => name);

const told = {
  tasks: { tasks: [task(41, "Dry the proofs"), task(4, "Order paper")] },
  closed: { tasks: [task(7, "Order ink", "done")] },
  runs: {
    runs: [{ run: 41, for: "task", task: 7, started: "", outcome: "finished" }],
    tasks: { 7: "Order ink" },
    errands: {},
    more: false,
  } as Runs,
};

test("everything that was told can be gone to, and has its own address", () => {
  expect(things(told).map(({ to }) => to)).toEqual([
    "/tasks/41",
    "/tasks/4",
    "/tasks/7",
    "/journal/41",
  ]);
});

test("every word has to be there, in any order and in any case", () => {
  const all = things(told);
  expect(search("ORDER paper", all).map(({ to }) => to)).toEqual(["/tasks/4"]);
  expect(search("paper  order ", all).map(({ to }) => to)).toEqual([
    "/tasks/4",
  ]);
  expect(search("order glue", all)).toEqual([]);
});

test("a number finds what has it before what only holds it", () => {
  const all = [
    { to: "/tasks/141", icon: "", kind: "Task", name: "x", number: "141" },
    { to: "/tasks/3", icon: "", kind: "Task", name: "41 sheets", number: "3" },
    { to: "/tasks/41", icon: "", kind: "Task", name: "y", number: "41" },
  ];
  expect(search("41", all).map(({ to }) => to)).toEqual([
    "/tasks/41",
    "/tasks/141",
    "/tasks/3",
  ]);
  expect(search("task 41", all)[0]?.to).toBe("/tasks/41");
});

test("full-width letters and digits are the same as the narrow ones", () => {
  expect(search("４１　ＤＲＹ", things(told))[0]?.to).toBe("/tasks/41");
});

test("without words the first ones are there, and never more than fit", () => {
  const all = Array.from({ length: 50 }, (_, n) => ({
    to: `/${n}`,
    icon: "",
    kind: "",
    name: `${n}`,
  }));
  expect(names("", all)[0]).toBe("0");
  expect(names("", all).length).toBeLessThan(20);
});

test("what waits is found by its title, and what came by its words", () => {
  const desk = {
    tasks: {},
    errands: {},
    signed_out: [],
    actions: [],
    crew: [],
    reports: [],
    asking: [{ ...task(9, "Choose the cover"), question: "Blue?" }],
    news: { rules: null, policy: null, forgotten: null },
  } as unknown as Desk;
  const item = {
    n: 12,
    service: "slack",
    who: "Mio",
    thing: null,
    text: "A word on the order\nThe ink is late",
    entity: "C1",
  } as Item;
  const all = things({ desk, items: { items: [item] } });
  expect(search("cover", all)[0]?.to).toBe("/wait/question-9");
  expect(search("blue", all)[0]?.to).toBe("/wait/question-9");
  expect(search("mio ink", all)[0]?.to).toBe("/inbox/12");
});
