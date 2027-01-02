import { expect, test } from "bun:test";
import { changes } from "./changes.ts";

const told = (before: string, after: string) =>
  changes(before, after).map(({ how, text }) => `${how} ${text}`);

test("a line that was rewritten is gone and another has come", () => {
  expect(told("a\nold\nb", "a\nnew\nb")).toEqual([
    "same a",
    "gone old",
    "come new",
    "same b",
  ]);
});

test("a line put in between leaves its neighbours as they were", () => {
  expect(told("a\nb", "a\nx\nb")).toEqual(["same a", "come x", "same b"]);
  expect(told("a\nx\nb", "a\nb")).toEqual(["same a", "gone x", "same b"]);
});

test("what is far from any change is left out, and that is told", () => {
  const before = "1\n2\n3\n4\n5\n6\n7\n8";
  expect(told(before, before.replace("8", "eight"))).toEqual([
    "skip ",
    "same 6",
    "same 7",
    "gone 8",
    "come eight",
  ]);
});

test("two changes apart are both told, with a gap between them", () => {
  const before = "a\n1\n2\n3\n4\n5\n6\nb";
  expect(told(before, before.replace("a", "A").replace("b", "B"))).toEqual([
    "gone a",
    "come A",
    "same 1",
    "same 2",
    "skip ",
    "same 5",
    "same 6",
    "gone b",
    "come B",
  ]);
});

test("the same text has no changes", () => {
  expect(changes("a\nb", "a\nb")).toEqual([]);
});

test("every line stays told in a text too long to be compared", () => {
  const many = (word: string) =>
    Array.from({ length: 3000 }, (_, at) => `${word}${at}`).join("\n");
  const all = changes(many("a"), many("b"));
  expect(all.filter(({ how }) => how === "gone")).toHaveLength(3000);
  expect(all.filter(({ how }) => how === "come")).toHaveLength(3000);
});
