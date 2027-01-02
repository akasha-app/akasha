import { expect, test } from "bun:test";
import type { Action, Desk, Wait } from "../src/desk.ts";
import {
  apart,
  askKey,
  asksOf,
  byUrgency,
  carries,
  gather,
  hold,
  nameIn,
  placeOf,
} from "./matters.ts";

const action = (id: string, over: Partial<Action> = {}) =>
  ({
    id,
    wait: `action:${id}@1`,
    ref: `${id}:1`,
    caller: { is: "secretary" },
    subject: "task-7",
    task: 7,
    unseen: [],
    target: null,
    created: "2027-01-02T01:00:00Z",
    ...over,
  }) as Action;
const acts = (...actions: Action[]): Wait => ({
  kind: "act",
  id: `act-${actions[0]?.id}`,
  at: "",
  actions,
});
const desk = (...actions: Action[]): Desk => ({
  tasks: { 7: "Tell of the opening", 8: "Mend the page" },
  errands: {},
  passkey: true,
  holds: false,
  per_day: 20,
  gate: null,
  stops: null,
  lost: [],
  news: { rules: null, policy: null, forgotten: null },
  signed_out: [],
  actions,
  asking: [],
  crew: [],
  reports: [],
  held: [],
});
const gathered = (of: Desk) => gather(of, asksOf(of));

test("what is asked for one task is told as one matter", () => {
  const other = { task: 7, subject: "a thread" };
  const matters = gathered(
    desk(
      action("a1"),
      action("a2"),
      action("a3", other),
      action("a4", { task: 8, subject: "task-8" }),
    ),
  );
  expect(matters.map(({ title, asks }) => [title, asks.length])).toEqual([
    ["Tell of the opening", 2],
    ["Mend the page", 1],
  ]);
});

test("what another AI asks for goes by its name, not by a task", () => {
  const caller = { is: "ai", id: "x", name: "Brush" } as const;
  const [matter] = gathered(desk(action("a1", { caller, task: null })));
  expect(matter?.title).toContain("Brush");
});

test("a matter stays in its place once it is settled", () => {
  const before = gathered(
    desk(action("a1"), action("a2", { task: 8, subject: "task-8" })),
  );
  const after = gathered(
    desk(
      action("a3", { task: null, subject: "new", summary: "x" }),
      action("a2", { task: 8, subject: "task-8" }),
    ),
  );
  expect(hold(before, after).map(({ task }) => task)).toEqual([7, 8, null]);
});

test("what is asked in another place by now is not taken for settled", () => {
  const all = gathered(desk(action("a1"), action("a2", { subject: "other" })));
  const [first = "", second = ""] = all[0]?.asks ?? [];
  expect(hold(all, [], [first])[0]?.asks).toEqual([second]);
  expect(hold(all, [], [first, second])).toEqual([]);
});

test("a group of actions keeps its name when the first of it is settled", () => {
  expect(askKey(acts(action("a1"), action("a2")))).toBe(
    askKey(acts(action("a2"))),
  );
  expect(askKey(acts(action("a1", { unseen: ["U+200B"] })))).not.toBe(
    askKey(acts(action("a1"))),
  );
});

const report = { waits: ["action:a1@1"], carried: ["action:a2@1"] };
const pressing = (...waits: string[]) => ({
  waits: waits.map((wait) => ({ wait })),
});

test("what a report asks is asked there, also once it changed", () => {
  const of = { urgent: pressing(), later: [] };
  const at = (one: Action) => placeOf(acts(one), of, report);
  expect(at(action("a1"))).toBe("brief");
  expect(at(action("a1", { wait: "action:a1@2" }))).toBe("brief");
  expect(at(action("a2"))).toBe("brief");
  expect(at(action("a9"))).toBe("next");
});

test("what is urgent is so for all that is asked with it", () => {
  const of = { urgent: pressing("action:a2@1"), later: [] };
  expect(placeOf(acts(action("a1"), action("a2")), of, report)).toBe("urgent");
});

test("what was put off comes later, until it says something else", () => {
  const of = { urgent: pressing(), later: [{ wait: "action:a1@1" }] };
  expect(placeOf(acts(action("a1")), of, report)).toBe("next");
  expect(placeOf(acts(action("a1", { wait: "action:a1@2" })), of, report)).toBe(
    "brief",
  );
});

test("only what was asked before in the same words still waits from before", () => {
  expect(carries(report, acts(action("a2")))).toBe(true);
  expect(carries(report, acts(action("a2", { wait: "action:a2@2" })))).toBe(
    false,
  );
  expect(carries(report, acts(action("a1"), action("a2")))).toBe(false);
});

const asking = { id: 7, wait: "question:7.1", parts: [], updated: "" };
const everything: Desk = {
  ...desk(action("a1")),
  asking: [asking as Partial<Desk["asking"][0]> as Desk["asking"][0]],
  crew: [
    {
      id: 4,
      wait: "crew:4",
      errand: 1,
      run: null,
      task: 8,
      folder: "/work/page",
      what: "make",
      detail: "",
      unseen: [],
      options: [],
      at: "",
    },
  ],
  signed_out: [
    {
      id: "c1",
      wait: "account:c1",
      name: "Studio",
      service: "slack",
      tells_news: true,
    },
  ],
  reports: [
    {
      id: "8.1",
      task: 8,
      title: "Mend the page",
      at: "",
      until: null,
      because: null,
      text: "",
      html: null,
    },
  ],
};

test("a report asks by the names the server gave", () => {
  const of = { urgent: pressing(), later: [] };
  const all = ["question:7.1", "crew:4", "account:c1"];
  const asked = { waits: all, carried: [] };
  const places = asksOf(everything).map((wait) => [
    wait.kind,
    placeOf(wait, of, asked),
  ]);
  expect(places).toEqual([
    ["signin", "brief"],
    ["act", "next"],
    ["crew", "brief"],
    ["question", "brief"],
  ]);
});

test("a question that came in the place of another is for the next report", () => {
  const of = { urgent: pressing(), later: [] };
  const [wait] = asksOf({ ...desk(), asking: everything.asking });
  if (!wait) throw new Error("nothing waits");
  const before = { waits: ["question:7.0"], carried: [] };
  expect(placeOf(wait, of, before)).toBe("next");
});

test("a report of a task is asked about only where it is urgent", () => {
  const urgent = pressing("report:8.1").waits;
  const kinds = (waits: { wait: string }[]) =>
    asksOf(everything, waits).map(({ kind }) => kind);
  expect(kinds([])).not.toContain("report");
  expect(kinds(urgent)).toContain("report");
});

test("what is over first is asked first", () => {
  const waits = pressing("crew:4", "action:a1@1").waits;
  expect(byUrgency(asksOf(everything), waits).map(({ kind }) => kind)).toEqual([
    "crew",
    "act",
    "signin",
    "question",
  ]);
});

test("a report is spoken of by the name it has for what changed since", () => {
  const changed = acts(action("a1", { wait: "action:a1@2" }));
  expect(nameIn(changed, ["crew:4", "action:a1@1"])).toBe("action:a1@1");
  expect(nameIn(changed, ["crew:4"])).toBeUndefined();
});

test("what is urgent stands in the order in which it is over, whatever it belongs to", () => {
  const all = desk(
    action("a1"),
    action("a2", { task: 8, subject: "task-8" }),
    action("a3", { subject: "a thread" }),
  );
  const over = [{ wait: "action:a3@1" }, { wait: "action:a2@1" }];
  const sheets = apart(all, byUrgency(asksOf(all), over));
  expect(sheets.map(({ task }) => task)).toEqual([7, 8, 7]);
  expect(sheets.map(({ asks }) => asks)).toEqual(
    sheets.map(({ key }) => [key]),
  );
});
