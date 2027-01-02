import { expect, test } from "bun:test";
import type { Desk } from "../src/desk.ts";
import type { Item, Runs, Task } from "../src/records.ts";
import {
  around,
  counts,
  offered,
  search,
  seenAfter,
  type Thing,
  things,
} from "./finder.ts";
import type { Briefs } from "./reports.ts";

const task = (id: number, title: string, state: Task["state"] = "due") =>
  ({ id, title, state, ref: `${id}@1` }) as Task;
const names = (words: string, of: Thing[]) =>
  search(words, of).map(({ name }) => name);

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

test("one kind can be looked through alone, and is counted", () => {
  const all = things(told);
  expect(search("order", all, "journal").map(({ to }) => to)).toEqual([
    "/journal/41",
  ]);
  expect(counts("order", all)).toEqual({
    tasks: 2,
    inbox: 0,
    journal: 1,
    sent: 0,
  });
});

test("what is found by its words shows where they stand", () => {
  const thing = {
    to: "/inbox/1",
    icon: "",
    kind: "Arrived",
    name: "A letter",
    words: "Mio\nwrote that the blue ink is late this time",
  };
  expect(around("INK", thing)).toMatch(/^….*blue ink is late this time$/);
  expect(around("letter", thing)).toBeUndefined();
  expect(around("glue", thing)).toBeUndefined();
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

const thing = (to: string) => ({ to, icon: "", kind: "x", name: to });

test("before a word is written, a few that wait and those seen last are there", () => {
  const waits = [1, 2, 3, 4, 5].map((n) => thing(`/wait/question:${n}`));
  const tasks = [1, 2, 3, 4, 5, 6, 7].map((n) => thing(`/tasks/${n}`));
  const seen = ["/tasks/7", "/sent/gone", "/tasks/2"];
  const all = [thing("/settings"), ...waits, ...tasks];
  const of = offered(all, seen, "/tasks/1");
  expect(of.waits.map(({ to }) => to)).toEqual([
    "/wait/question:1",
    "/wait/question:2",
    "/wait/question:3",
  ]);
  expect(of.waiting).toBe(5);
  expect(of.seen.map(({ to }) => to)).toEqual(["/tasks/7", "/tasks/2"]);
});

test("the page one is on is not offered as one seen before", () => {
  const all = [thing("/tasks/1"), thing("/tasks/2")];
  const of = offered(all, ["/tasks/1", "/tasks/2"], "/tasks/1");
  expect(of.seen.map(({ to }) => to)).toEqual(["/tasks/2"]);
});

test("what was seen last comes first and only once, and a list is no thing", () => {
  expect(seenAfter(["/tasks/1", "/sent/2"], "/sent/2")).toEqual([
    "/sent/2",
    "/tasks/1",
  ]);
  expect(seenAfter(["/tasks/1"], "/tasks")).toEqual(["/tasks/1"]);
  expect(seenAfter(["/tasks/1"], "/wait/question:1")).toEqual(["/tasks/1"]);
  expect(seenAfter(["/tasks/1"], "/settings/look")).toEqual(["/tasks/1"]);
  const many = Array.from({ length: 40 }, (_, n) => `/tasks/${n}`);
  expect(seenAfter(many, "/rules/3").length).toBeLessThanOrEqual(12);
});

test("what waits is found by its title, and what came by its words", () => {
  const desk = {
    tasks: {},
    errands: {},
    signed_out: [],
    actions: [],
    crew: [],
    reports: [],
    asking: [
      {
        ...task(9, "Choose the cover"),
        question: "Blue?",
        wait: "question:9.2",
      },
    ],
    news: { rules: null, policy: null, forgotten: null },
  } as Partial<Desk> as Desk;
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

test("what is urgent comes first among what waits, in the order it is told of", () => {
  const asking = [1, 2, 3, 4].map((id) => ({
    ...task(id, `Question ${id}`),
    question: "?",
    wait: `question:${id}.1`,
  }));
  const desk = {
    tasks: {},
    errands: {},
    signed_out: [],
    actions: [],
    crew: [],
    reports: [],
    asking,
    news: { rules: null, policy: null, forgotten: null },
  } as Partial<Desk> as Desk;
  const pressing = (wait: string) => ({ wait });
  const briefs = {
    urgent: {
      waits: [
        pressing("question:4.1"),
        pressing("question:3.1"),
        pressing("question:2.1"),
      ],
    },
  } as Partial<Briefs> as Briefs;
  const order = (told: Parameters<typeof things>[0]) =>
    things(told).map(({ to }) => to);
  expect(order({ desk, briefs })).toEqual([
    "/wait/question-4",
    "/wait/question-3",
    "/wait/question-2",
    "/wait/question-1",
  ]);
  expect(order({ desk })[0]).toBe("/wait/question-1");
});
