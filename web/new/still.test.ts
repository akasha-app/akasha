import { expect, test } from "bun:test";
import { holding, REST, together } from "./still.ts";

test("presses are dropped for a moment after something moved", () => {
  const hold = holding();
  expect(hold.isHeld(0)).toBe(false);
  hold.moved(200);
  expect(hold.isHeld(200)).toBe(true);
  expect(hold.isHeld(200 + REST - 1)).toBe(true);
  expect(hold.isHeld(200 + REST)).toBe(false);
});

test("what moves again in that moment is given another one", () => {
  const hold = holding();
  hold.moved(200);
  hold.moved(500);
  expect(hold.isHeld(500 + REST - 1)).toBe(true);
  expect(hold.isHeld(500 + REST)).toBe(false);
});

test("a frame that never rests leaves half the time to answer in", () => {
  const hold = holding();
  let held = 0;
  let longest = 0;
  let run = 0;
  for (let at = 0; at < 20_000; at += 10) {
    if (at % 50 === 0) hold.moved(at);
    run = hold.isHeld(at) ? run + 10 : 0;
    if (run) held += 10;
    longest = Math.max(longest, run);
  }
  expect(longest).toBeLessThanOrEqual(1_000);
  expect(held).toBeLessThanOrEqual(11_000);
});

test("frames that take turns leave half the time to answer in as well", () => {
  for (const turns of [
    [0, 400, 800, 1_200, 1_600],
    // One that may hold no more moves right after each of the others.
    [0, 10, 400, 410, 800, 810, 1_200, 1_210, 1_600, 1_610],
  ]) {
    const all = together();
    const restless = holding(all);
    const holds = turns.map((from) => ({
      from,
      hold: from % 100 ? restless : holding(all),
    }));
    let held = 0;
    let longest = 0;
    let run = 0;
    for (let at = 0; at < 20_000; at += 10) {
      for (const { from, hold } of holds)
        if (at % 2_000 === from) hold.moved(at);
      run = holds.some(({ hold }) => hold.isHeld(at)) ? run + 10 : 0;
      if (run) held += 10;
      longest = Math.max(longest, run);
    }
    expect(longest).toBeLessThanOrEqual(2_000);
    expect(held).toBeLessThanOrEqual(12_000);
  }
});
