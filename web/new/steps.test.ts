import { expect, test } from "bun:test";
import { type Call, callState, type LedgerEntry } from "../src/records.ts";
import { callSteps } from "./steps.ts";

const sent = (with_: Partial<Call>): Call => ({
  call: "c1",
  service: "slack",
  account: "studio",
  tool: "message.post",
  targets: ["#shelves"],
  state: "done",
  created: "2027-01-02T09:00:00Z",
  at: "2027-01-02T09:05:00Z",
  summary: null,
  text: "New",
  task: null,
  ai: null,
  decided: null,
  before: null,
  ...with_,
});
const answered: LedgerEntry[] = [
  {
    n: 2,
    at: "2027-01-02T09:04:00Z",
    event: "answered",
    call: "c1",
    words: "",
  },
];

test("an action is told step by step, with the text before the person's own", () => {
  const decided = { by: "person", yes: true, changed: true };
  const steps = callSteps(sent({ before: "Old", decided }), answered);
  expect(steps.map(({ at }) => at?.slice(11, 16))).toEqual([
    "09:00",
    "09:04",
    "09:05",
  ]);
  expect(steps.map(({ before }) => before)).toEqual([
    undefined,
    "Old",
    undefined,
  ]);
  expect(steps.at(-1)?.words).toBe("Posted");
});

test("what the person refused ends with that, and is not told twice", () => {
  const call = sent({
    state: "stopped",
    decided: { by: "person", yes: false },
  });
  expect(callSteps(call, answered)).toHaveLength(2);
});

test("an action nobody knows the end of says so last", () => {
  const rule = "allow message.post at studio";
  const call = sent({ state: "unknown", decided: { by: "rule", rule } });
  const steps = callSteps(call, []);
  expect(steps.at(-1)?.words).toBe(callState(call)[1]);
  expect(steps[1]?.at).toBeNull();
  expect(steps[1]?.words).not.toContain(rule);
});
