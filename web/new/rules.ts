import type { Rule } from "../src/rules.ts";

/** The rules by what they decide. One that fits nothing stands apart, since
 * the person has to mend it, and so does one that is over, which no longer
 * decides anything. */
export function sortRules(rules: Rule[]) {
  const holding = (way: Rule["decision"]) =>
    rules.filter((rule) => !rule.over && !rule.lost && rule.decision === way);
  return {
    mend: rules.filter((rule) => rule.lost && !rule.over),
    ways: {
      allow: holding("allow"),
      ask: holding("ask"),
      never: holding("never"),
    },
    over: rules.filter((rule) => rule.over),
  };
}
