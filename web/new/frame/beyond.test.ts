import { expect, test } from "bun:test";
import { beyond } from "./beyond.ts";

const box = (scrollLeft: number, scrollWidth = 1000, clientWidth = 400) =>
  beyond({ scrollLeft, scrollWidth, clientWidth });

test("a box tells on which sides it goes on", () => {
  expect(box(0)).toBe("right");
  expect(box(300)).toBe("left right");
  expect(box(600)).toBe("left");
});

test("one that is seen whole tells nothing, not even for a part of a pixel", () => {
  expect(box(0, 400)).toBe("");
  expect(box(0, 401)).toBe("");
  expect(box(599.5)).toBe("left");
});
