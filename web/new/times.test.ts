import { expect, test } from "bun:test";
import { another, isSame, tidy } from "./times.ts";

test("the times are kept in their order, and none twice", () => {
  expect(tidy(["18:00", "08:30", "18:00"])).toEqual(["08:30", "18:00"]);
});

test("a time that was not filled in is none", () => {
  expect(tidy(["", "08:30"])).toEqual(["08:30"]);
  expect(tidy([""])).toEqual([]);
});

test("only what would be kept otherwise is a change", () => {
  const kept = { report: ["08:30", "18:00"], daily: [] };
  expect(isSame(kept, { report: ["18:00", "08:30"], daily: [""] })).toBe(true);
  expect(isSame(kept, { report: ["08:30"], daily: [] })).toBe(false);
  expect(isSame(kept, { ...kept, daily: ["21:00"] })).toBe(false);
});

test("one more time is never one that is there", () => {
  const all: string[] = [];
  for (let n = 0; n < 24; n++) all.push(another(all));
  expect(new Set(all).size).toBe(24);
  expect(all.every((one) => /^([01]\d|2[0-3]):[0-5]\d$/.test(one))).toBe(true);
});
