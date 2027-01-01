import { expect, test } from "bun:test";
import {
  type Action,
  type Desk,
  isNamed,
  likes,
  reachWords,
  waiting,
  waitTitle,
} from "./desk.ts";

const action = (id: string, with_: Partial<Action> = {}) =>
  ({
    id,
    ref: `${id}@1`,
    caller: { is: "secretary" },
    subject: "task:4",
    service: "slack",
    account: "studio",
    action: "message.post",
    target: { id: "C1", name: "#proofs" },
    shows: "The proofs are dry.",
    text: null,
    task: 4,
    unseen: [],
    created: "2026-12-21T09:00:00Z",
    ...with_,
  }) as Action;

const desk = (with_: Partial<Desk>) =>
  ({
    tasks: { 4: "Dry the proofs" },
    errands: {},
    news: { rules: null, policy: null, forgotten: null },
    signed_out: [],
    actions: [],
    asking: [],
    crew: [],
    reports: [],
    ...with_,
  }) as unknown as Desk;

const groups = (...actions: Action[]) =>
  waiting(desk({ actions })).asks.map((wait) =>
    wait.kind === "act" ? wait.actions.map((one) => one.id) : [],
  );

test("what one piece of work asks for is decided on together", () => {
  const other = action("3", { subject: "task:5" });
  expect(groups(action("1"), other, action("2"))).toEqual([["1", "2"], ["3"]]);
});

test("another AI, and a text that hides something, stand alone", () => {
  const ai = action("2", { caller: { is: "ai", id: "x", name: "Secretary" } });
  const hides = ["3", "4"].map((id) => action(id, { unseen: ["U+202E"] }));
  expect(groups(action("1"), ai, ...hides)).toEqual([
    ["1"],
    ["2"],
    ["3"],
    ["4"],
  ]);
});

test("an address still leads to the rest once one of them is settled", () => {
  const [both] = waiting(desk({ actions: [action("1"), action("2")] })).asks;
  expect(both && isNamed(both, "act-2")).toBe(true);
  const [rest] = waiting(desk({ actions: [action("2")] })).asks;
  expect(rest && isNamed(rest, "act-2")).toBe(true);
  expect(rest && isNamed(rest, "act-1")).toBe(false);
});

test("several go by the name of their work, and one by what it does", () => {
  const told = desk({ actions: [action("1"), action("2")] });
  const title = (of: Desk) => waiting(of).asks.map((one) => waitTitle(of, one));
  expect(title(told)).toEqual(["Dry the proofs"]);
  expect(title(desk({ actions: [action("1")] }))).toEqual(["Post to #proofs"]);
});

test("a rule is named once for actions that are alike", () => {
  const elsewhere = { target: { id: "C2", name: "#proofs" } };
  const those = [action("1"), action("2"), action("3", elsewhere)];
  expect(likes(those)).toHaveLength(2);
});

test("who can see an action is told in words", () => {
  const reach = { public: false, people: 3, outside: 1, apps: 0 };
  expect(reachWords({ kind: "public channel", ...reach })).toBe(
    "public channel, 3 people, 1 from outside",
  );
  expect(
    reachWords({ ...reach, kind: "wiki", public: true, people: 0, outside: 0 }),
  ).toBe("wiki, anybody can see it");
  expect(reachWords(null)).toBe("");
});
