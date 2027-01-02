import { expect, test } from "bun:test";
import type { Rule } from "../src/rules.ts";
import { sortRules } from "./rules.ts";

const rule = (id: string, with_: Partial<Rule> = {}) =>
  ({ id, decision: "allow", over: false, lost: false, ...with_ }) as Rule;

test("each rule stands in one place, and one that is over needs no mending", () => {
  const sorted = sortRules([
    rule("holds"),
    rule("asks", { decision: "ask" }),
    rule("lost", { lost: true, decision: "never" }),
    rule("over", { over: true, lost: true }),
  ]);
  const ids = (of: Rule[]) => of.map(({ id }) => id);
  expect(ids(sorted.mend)).toEqual(["lost"]);
  expect(ids(sorted.ways.allow)).toEqual(["holds"]);
  expect(ids(sorted.ways.ask)).toEqual(["asks"]);
  expect(ids(sorted.ways.never)).toEqual([]);
  expect(ids(sorted.over)).toEqual(["over"]);
});
