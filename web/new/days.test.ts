import { expect, test } from "bun:test";
import { beside, dayName, dayOf } from "./days.ts";

test("a day is turned to the one beside it, over the end of a year", () => {
  const day = dayOf("2027-01-01");
  expect(day && dayName(beside(day, -1))).toBe("2026-12-31");
});

test("what names no day is none", () => {
  expect(dayOf("2027-02-30")).toBeUndefined();
  expect(dayOf("yesterday")).toBeUndefined();
});

test("the last moment of a day is a part of it", () => {
  const last = new Date(2027, 0, 2, 23, 59, 59, 999);
  expect(dayOf("2027-01-02")?.getTime()).toBe(last.getTime());
});
