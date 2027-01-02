import { expect, test } from "bun:test";
import {
  type Action,
  askedWhy,
  type Brief,
  type Desk,
  isFinal,
  isNamed,
  likes,
  outcomes,
  reachWords,
  stillWaits,
  waiting,
  waitLine,
  waitTitle,
} from "./desk.ts";

const action = (id: string, with_: Partial<Action> = {}) =>
  ({
    id,
    ref: `${id}@1`,
    wait: `action:${id}@1`,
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

test("what cannot be undone is told of what others see as well", () => {
  for (const kind of ["reaching", "final"] as const) {
    const told = (can_be_undone: boolean | null) =>
      isFinal(action("1", { class: kind, can_be_undone }));
    expect([told(false), told(true), told(null)]).toEqual([true, false, false]);
  }
});

test("who is asked again is told what was lost since they agreed", () => {
  const why = (with_: Partial<Action>) => askedWhy(action("1", with_));
  const lost = { why: "undo_lost", undo_lost: true };
  expect(why({ ...lost, can_be_undone: false })).toBe(
    "Since it was agreed to, it turned out that it cannot be undone.",
  );
  expect(why({ ...lost, can_be_undone: null })).toBe(
    "It could be undone when it was agreed to. Now nobody knows whether it can.",
  );
  const more = { why: "it_changed", can_be_undone: false };
  expect(why({ ...more, undo_lost: true })).toMatch(
    /^It changed since .* cannot be undone\.$/,
  );
  expect(why({ ...more, undo_lost: false })).not.toContain("undone");
});

test("who let the like of it pass is told that this goes further", () => {
  const why = askedWhy(action("1", { why: "beyond_consent" }));
  expect(why).toContain("until this work is over");
  expect(why).toContain("this one alone");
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

const brief = (with_: Partial<Brief>) =>
  ({
    id: 3,
    kind: "report",
    planned: "2026-12-21T09:00:00Z",
    at: "2026-12-21T09:00:02Z",
    plan: null,
    ended: [],
    waits: [],
    carried: [],
    passages: [],
    read: false,
    ...with_,
  }) as Brief;

test("a report waits to be read until it was", () => {
  const briefs = [brief({ id: 4 }), brief({ read: true })];
  const { asks, reads } = waiting(desk({}), briefs);
  expect(asks).toEqual([]);
  expect(reads.map((one) => one.id)).toEqual(["brief-4"]);
});

test("a report leads to what it asked about and still waits", () => {
  const told = desk({ actions: [action("1"), action("2")] });
  const waits = ["action:2@1", "question:9.9"];
  const ids = stillWaits(told, waits).map((one) => one.id);
  expect(ids).toEqual(["act-1"]);
  const asked = brief({ waits, carried: ["crew:1"], ended: [4] });
  const [wait] = waiting(told, [asked]).reads;
  expect(wait && waitLine(told, wait)).toBe("1 done, 3 to answer");
});

test("a report holds how its tasks ended, and not what came later", () => {
  const report = (task: number, at: string) =>
    ({ id: `${task}.1`, task, at }) as Desk["reports"][number];
  const told = desk({
    reports: [
      report(4, "2026-12-21T08:00:00Z"),
      report(4, "2026-12-21T10:00:00Z"),
      report(5, "2026-12-21T08:00:00Z"),
    ],
  });
  const at = outcomes(told, brief({ ended: [4] })).map((one) => one.at);
  expect(at).toEqual(["2026-12-21T08:00:00Z"]);
});
