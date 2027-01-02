import { expect, test } from "bun:test";
import {
  isBelow,
  type Now,
  outcomeWords,
  problemWords,
  runTitle,
  summary,
  waitPlace,
  waits,
  waitTitle,
  warnings,
  whyWords,
} from "./now.ts";

const now = (with_: Partial<Now> = {}): Now => ({
  page: "1",
  serving: "2027-01-05T08:00:00Z",
  at_login: null,
  problems: [],
  unable: [],
  unanswered: 0,
  today: {},
  running: [],
  waiting: [],
  questions: 0,
  unread_reports: 0,
  latest: [],
  usage: {},
  tasks: { 7: "Count the crates" },
  errands: { 4: { task: 7, about: "Look into the shelves" } },
  ...with_,
});
const started = "2027-01-05T09:00:00Z";

test("a run is named by what it is about", () => {
  const title = (job: object) =>
    runTitle(now(), { run: 1, started, for: "task", ...job });
  expect(title({ task: 7 })).toBe("Count the crates");
  expect(title({ for: "errand", errand: 4, task: 7 })).toBe(
    "Look into the shelves",
  );
  expect(title({ task: 8 })).toBe("Task 8");
  expect(title({ for: "items", sources: ["notes", "mail"] })).toBe(
    "What arrived from notes, mail",
  );
});

test("what waits leads to where more is told", () => {
  const place = (waiting: object) =>
    waitPlace(now(), { why: "running", ...waiting });
  expect(place({ task: 7 })).toBe("/tasks/7");
  expect(place({ errand: 4 })).toBe("/tasks/7");
  expect(place({ errand: 5 })).toBe("/inbox");
  expect(place({ items: 2 })).toBe("/inbox");
  expect(waitTitle(now(), { items: 1, why: null })).toBe(
    "1 thing that arrived",
  );
});

test("agents that cannot work are told of by reason, with what waits", () => {
  const since = (hour: number) => `2027-01-05T0${hour}:00:00Z`;
  const unable = [
    { who: "secretary", code: "unpaid", since: since(3) },
    { who: "triage", code: "unpaid", since: since(2) },
    { who: "gate", code: "agent_failed", since: since(4) },
  ];
  const all = warnings(now({ unable, unanswered: 2 }));
  expect(all).toHaveLength(2);
  expect(all[0]?.title).toMatch(/^The secretary, The sorting .* cannot work/);
  expect(all[0]?.why).toContain("plan");
  expect(all[0]?.why).toContain("2 messages wait");
  expect(all[0]?.what).toContain("Renew or pay");
  expect(all[1]?.why).toContain("agent_failed");
  expect(all[1]?.why).not.toContain("wait for an answer");
  expect(warnings(now())).toEqual([]);
});

test("a question of the Mac that holds Gate up is told of above each page", () => {
  const asks = { what: "gate", code: "asks_for_key", words: "" };
  const starts = { ...asks, code: "starting" };
  const unable = [{ who: "crew", code: "unpaid", since: started }];
  const all = warnings(now({ problems: [asks], unable }));
  expect(all).toHaveLength(2);
  expect(all[0]?.title).toContain("Answer the question");
  expect(all[0]?.why).toContain("nothing reaches you");
  expect(warnings(now({ problems: [starts] }))).toEqual([]);
  expect([asks, starts].filter(isBelow)).toEqual([starts]);
});

test("each agent is signed in by a command of its own", () => {
  const unable = ["secretary", "triage", "crew"].map((who) => ({
    who,
    code: "signed_out",
    since: started,
  }));
  const what = warnings(now({ unable })).map((one) => one.what);
  expect(what[0]).toContain("`akasha agent`");
  expect(what[1]).toContain("`akasha agent triage`");
  expect(what[2]).toContain("your own agent");
});

test("questions and reports wait for the person, also when nobody counted", () => {
  expect(waits(now({ questions: 2, unread_reports: 1 }))).toBe(3);
  expect(waits(now({ questions: null }))).toBe(0);
  expect(waits(undefined)).toBe(0);
});

test("a run tells what was kept from it", () => {
  const told = outcomeWords({
    run: 1,
    for: "task",
    started,
    outcome: "timed_out",
    error: "no_answer",
    refused: 2,
    hosts: ["example.com"],
  });
  expect(told).toBe(
    "Took too long, no_answer, 2 refused, not let through to example.com",
  );
});

test("a code this page does not know is shown as it is", () => {
  expect(whyWords("moon")).toBe("moon");
  expect(outcomeWords({ run: 1, for: "task", started, outcome: "moon" })).toBe(
    "moon",
  );
  const words = "Problem with cortex: storage_error";
  expect(
    problemWords({ what: "cortex", code: "storage_error", words }),
  ).toEqual(["Problem with cortex", "storage_error"]);
});

test("that the check of what others write fails is told with what follows", () => {
  const words = "The latest could not be checked.";
  const told = (code: string) =>
    problemWords({ what: "screening", code, words });
  expect(told("failing")[0]).toBe("What others write is not being checked");
  expect(told("failing")[1]).toBe(words);
});

test("the page says first whether anything can start at all", () => {
  const running = [{ run: 1, for: "task" as const, started, task: 7 }];
  expect(summary(now({ serving: null, running }))).toContain("does not run");
  expect(summary(now({ running }))).toBe("Running: 1 of the secretary.");
  expect(summary(now())).toBe("Nothing runs and nothing waits.");
  for (const some of [{ questions: 1 }, { unread_reports: 1 }]) {
    const told = summary(now(some));
    expect(told).toContain("waits for you");
    expect(told).not.toContain("nothing waits");
  }
});
