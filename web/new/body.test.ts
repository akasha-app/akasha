import { expect, test } from "bun:test";
import { isMarked } from "./body.ts";
import { html } from "./drawn.testing.ts";

test("only a text with marks in it is drawn", () => {
  for (const text of ["14時で大丈夫です。", "One\ntwo\n\nthree  \nfour"])
    expect(isMarked(html(text))).toBe(false);
  for (const text of ["**Two** boxes", "- one", "`x`", "https://example.com/"])
    expect(isMarked(html(text))).toBe(true);
  expect(isMarked(null)).toBe(false);
});
