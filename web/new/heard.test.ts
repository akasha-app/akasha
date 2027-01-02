import { expect, test } from "bun:test";
import { asking, heardAs, isOneOf, pacing } from "./heard.ts";

test("what a frame may say is heard", () => {
  for (const said of [
    { says: "ready" },
    { says: "height", height: 120 },
    { says: "open", to: "https://example.com/" },
    { says: "enlarge", figure: 0 },
    { says: "heading", asked: 3, top: 1200 },
    { says: "close" },
  ])
    expect(heardAs(said)).toEqual(said as never);
});

test("anything of another shape is dropped", () => {
  for (const said of [
    undefined,
    null,
    "close",
    [],
    {},
    { says: "answer", yes: true },
    { says: "toString" },
    { says: "constructor" },
    { says: ["close"] },
    { says: "enlarge" },
    { says: "enlarge", figure: "0" },
    { says: "enlarge", figure: 0, title: "Allow this" },
    { says: "close", dialog: "ask" },
    { says: "height", height: "1px" },
    { says: "height", height: Number.NaN },
    { says: "height", height: Number.POSITIVE_INFINITY },
    { says: "heading", top: 1200 },
    { says: "heading", asked: 3, top: "1200" },
    { says: "heading", asked: 3, top: 0.5 },
    { says: "heading", asked: 0.5, top: 0 },
    { says: "heading", asked: 3, top: Number.NaN },
    { says: "heading", asked: 3, top: Number.POSITIVE_INFINITY },
    { says: "heading", asked: 3, top: 1e300 },
    { says: "heading", asked: 3, top: 0, words: "Allow this" },
    { says: "heading", top: 1200 },
    { says: "open", to: { href: "https://example.com/" } },
  ])
    expect(heardAs(said)).toBeUndefined();
});

test("only a figure that the text has is opened", () => {
  expect(isOneOf(0, 2)).toBe(true);
  expect(isOneOf(1, 2)).toBe(true);
  for (const figure of [2, -1, 0.5, Number.NaN, Number.POSITIVE_INFINITY])
    expect(isOneOf(figure, 2)).toBe(false);
  expect(isOneOf(0, 0)).toBe(false);
});

test("figures looked at one after another all open", () => {
  const pace = pacing();
  for (let now = 0; now < 60_000; now += 2_000)
    expect(pace.take(now)).toBe(true);
});

test("one that comes back each time it is closed is held off for a while", () => {
  const pace = pacing();
  const seen = Array.from({ length: 200 }, (_, n) => pace.take(n * 100));
  // Five within half a second, and no other for ten.
  expect(seen.slice(0, 5)).toEqual([true, true, true, true, true]);
  expect(seen.slice(5, 105)).not.toContain(true);
  expect(seen[105]).toBe(true);
});

test("one answer is taken for each question, and only its own", () => {
  const asked = asking();
  expect(asked.take(1, 0)).toBe(false);
  const first = asked.ask(0);
  expect(asked.take(first + 1, 10)).toBe(false);
  expect(asked.take(first, 20)).toBe(true);
  expect(asked.take(first, 30)).toBe(false);
});

test("a question gives way to the next, and is not kept open for long", () => {
  const asked = asking();
  const first = asked.ask(0);
  const second = asked.ask(100);
  expect(asked.take(first, 200)).toBe(false);
  expect(asked.take(second, 2_101)).toBe(false);
  const third = asked.ask(3_000);
  expect(asked.take(third, 5_000)).toBe(true);
  const fourth = asked.ask(6_000);
  asked.drop();
  expect(asked.take(fourth, 6_001)).toBe(false);
});
