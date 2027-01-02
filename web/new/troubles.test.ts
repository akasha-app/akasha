import { expect, test } from "bun:test";
import { troubles } from "./troubles.ts";

const problem = (what: string, code: string) => ({ what, code, words: "" });
const desk = { gate: null, stops: null, lost: [] };

test("that Gate does not run is told once", () => {
  const gate = problem("gate", "already_running");
  const told = troubles({ problems: [gate] }, { ...desk, gate });
  expect(told.map(([what]) => what)).toEqual(["Gate does not run"]);
  expect(troubles({ problems: [gate] }, desk)).toHaveLength(1);
});

test("what stands above every page is not told here again", () => {
  const gate = problem("gate", "asks_for_key");
  expect(troubles({ problems: [gate] }, { ...desk, gate })).toEqual([]);
  expect(troubles({ problems: [gate] }, desk)).toEqual([]);
});

test("unchecked words, a broken file and a rule without its action are told", () => {
  const lost = { rule: "never burn", decision: "never", everywhere: false };
  const told = troubles(
    { problems: [problem("screening", "timed_out")] },
    { gate: null, stops: "line 3", lost: [lost as never] },
  );
  expect(told.map(([what]) => what)).toEqual([
    "What others write is not being checked",
    "Nothing goes out",
    "A rule of yours fits nothing",
  ]);
  expect(told.map(([, , to]) => to)).toEqual([undefined, "/rules", "/rules"]);
});
