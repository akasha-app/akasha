import { expect, test } from "bun:test";
import {
  addressOf,
  byMonth,
  excerptWords,
  sinceOf,
  withoutTitle,
} from "./archive.ts";

test("a reference of another record stays one part of an address", () => {
  expect(addressOf("home/0a1b")).toBe("/archive/home%2F0a1b");
});

test("the title stands once, and a first heading that says more stays", () => {
  expect(withoutTitle("<h1>The kiln</h1>\n<p>x</p>", "The kiln")).toBe(
    "<p>x</p>",
  );
  const other = "<h1>The old kiln</h1><p>x</p>";
  expect(withoutTitle(other, "The kiln")).toBe(other);
  const later = "<p>x</p><h1>The kiln</h1>";
  expect(withoutTitle(later, "The kiln")).toBe(later);
});

test("documents stand by the month, and those without a day come last", () => {
  const day = (id: string, date: string | null) => ({ id, date });
  const groups = byMonth(
    [
      day("a", "2026-12-28"),
      day("b", null),
      day("c", "2026-12-02"),
      day("d", "2025-12-30"),
    ],
    "ja",
  );
  expect(groups.map(({ name, of }) => [name, of.map(({ id }) => id)])).toEqual([
    ["2026年12月", ["a", "c"]],
    ["2025年12月", ["d"]],
    ["日付なし", ["b"]],
  ]);
});

test("a stretch of time begins so many days before today", () => {
  const now = new Date(2027, 0, 2, 9);
  expect(sinceOf("30", now)).toBe("2026-12-03");
  expect(sinceOf("", now)).toBeUndefined();
  expect(sinceOf("nonsense", now)).toBeUndefined();
});

test("an excerpt is read without the marks of Markdown", () => {
  expect(excerptWords("- [x] Mugs **30**, see [[Notes|the notes]]")).toBe(
    "Mugs 30, see the notes",
  );
  expect(excerptWords("> Ask [the fair](https://fair.example) `now`")).toBe(
    "Ask the fair now",
  );
  // A name of a file or a product of two numbers is no mark.
  expect(excerptWords("snake_case_name and 2 * 3 * 4")).toBe(
    "snake_case_name and 2 * 3 * 4",
  );
});
