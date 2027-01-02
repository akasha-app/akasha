import { expect, test } from "bun:test";
import type { Now } from "../src/now.ts";
import { atWork, summary } from "./busy.ts";

const now = (with_: object) =>
  ({
    serving: "2027-01-02",
    running: [],
    waiting: [],
    ...with_,
  }) as Partial<Now> as Now;

test("a run that waits for the person is not told as one at work", () => {
  expect(atWork(3, 1)).toBe("2 at work, 1 held");
  expect(atWork(1, 1)).toBe("1 held");
  expect(atWork(2, 0)).toBe("2 at work");
  expect(atWork(0, 0)).toBe("");
});

test("what does not run is never told as idle", () => {
  expect(summary(now({ serving: null, running: [{}] }), 0)).toContain(
    "does not run",
  );
  expect(summary(now({ running: [{}] }), 0)).toBe("1 at work");
  expect(summary(now({ waiting: [{}] }), 0)).toContain("why below");
});
