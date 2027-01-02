import { expect, test } from "bun:test";
import { daysBeside } from "./diary.ts";

const days = ["2027-01-04", "2026-12-31", "2027-01-01"];

test("one leafs from a day to those on which something was written", () => {
  expect(daysBeside(days, "2027-01-01")).toEqual({
    before: "2026-12-31",
    after: "2027-01-04",
  });
  expect(daysBeside(days, "2026-12-31").before).toBeUndefined();
});

test("a day without an entry has its neighbours too", () => {
  expect(daysBeside(days, "2027-01-02")).toEqual({
    before: "2027-01-01",
    after: "2027-01-04",
  });
});
