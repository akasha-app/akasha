import { expect, test } from "bun:test";
import { groupRules, type Rule, ruleTitle, whereWords } from "./rules.ts";

const rule = (with_: Partial<Rule>): Rule => ({
  id: "a",
  at: 0,
  line: "",
  decision: "allow",
  who: null,
  calls_itself: null,
  unseen: [],
  account: "studio",
  service: "slack",
  action: "message.post",
  to: ["C9"],
  called: null,
  for_unknown: false,
  per_day: null,
  until: null,
  over: false,
  lost: false,
  ...with_,
});

test("a rule is told by what it is about", () => {
  expect(ruleTitle(rule({ called: "#proofs" }))).toBe("Post to #proofs");
  expect(ruleTitle(rule({ action: "*", to: [] }))).toBe("Anything at studio");
  expect(ruleTitle(rule({ account: "*", action: "burn", to: [] }))).toBe(
    "burn at any account",
  );
});

test("a rule for what nobody knows is not taken for one that holds anywhere", () => {
  const anywhere = whereWords(rule({ decision: "never", to: [] }));
  expect(whereWords(rule({ to: [], for_unknown: true }))).not.toBe(anywhere);
});

test("the place stands beside what the file calls it", () => {
  expect(whereWords(rule({ called: "#proofs" }))).toBe("C9 (#proofs)");
});

test("each rule stands in one group, and one that is over needs no mending", () => {
  const rules = [
    rule({ id: "holds" }),
    rule({ id: "lost", lost: true }),
    rule({ id: "over", over: true, lost: true }),
  ];
  const ids = groupRules(rules).map(({ of }) => of.map(({ id }) => id));
  expect(ids).toEqual([["lost"], ["holds"], ["over"]]);
});
