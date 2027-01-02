import { expect, test } from "bun:test";
import { name } from "./name.ts";

test("a thing keeps its name when it is taken up by another run", () => {
  expect(name({ run: 7, started: "2027-01-05" })).toBe(7);
  expect(name({ run: 7, errand: 3, started: "2027-01-05" })).toBe(7);
  for (const run of [null, 7, 8]) {
    expect(name({ task: {}, run, errands: [] })).toBeUndefined();
    expect(name({ errand: 3, run })).toBe(3);
    expect(name({ n: 88, run, task: 1 })).toBe(88);
  }
});

test("a document is named by its reference", () => {
  expect(name({ reference: "0a1b", title: "Kiln" })).toBe("0a1b");
});
