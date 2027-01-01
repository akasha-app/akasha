import { expect, test } from "bun:test";
import {
  type Now,
  outcomeWords,
  problemWords,
  runTitle,
  summary,
  waitPlace,
  waits,
  waitTitle,
  whyWords,
} from "./now.ts";

const now = (with_: Partial<Now> = {}): Now => ({
  page: "1",
  serving: "2027-01-05T08:00:00Z",
  at_login: null,
  problems: [],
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

test("the page says first whether anything can start at all", () => {
  const running = [{ run: 1, for: "task" as const, started, task: 7 }];
  expect(summary(now({ serving: null, running }))).toContain("does not run");
  expect(summary(now({ running }))).toBe("Running: 1 of the secretary.");
  expect(summary(now())).toBe("Nothing runs and nothing waits.");
});
