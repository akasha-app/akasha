import { expect, test } from "bun:test";
import { isWhole } from "./prose.ts";

test("a text that loses a word when it is drawn is noticed", () => {
  expect(isWhole("**Two** boxes", "Two boxes")).toBe(true);
  expect(isWhole("1. Two\n2. Boxes", "Two Boxes")).toBe(true);
  expect(isWhole("Seen <!-- hidden -->", "Seen")).toBe(false);
  expect(isWhole("pay pay", "pay")).toBe(false);
  expect(isWhole("見える\n\n[x]: https://evil.example", "見える")).toBe(false);
});
