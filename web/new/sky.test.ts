import { expect, test } from "bun:test";
import { skyOf } from "./sky.ts";

const at = (hour: number, minute = 0) =>
  skyOf(new Date(2027, 0, 2, hour, minute));

test("a page is opened under the sky of its hour", () => {
  expect(at(0)).toBe("night");
  expect(at(4)).toBe("dawn");
  expect(at(8)).toBe("morning");
  expect(at(12)).toBe("noon");
  expect(at(16)).toBe("afternoon");
  expect(at(19, 29)).toBe("dusk");
  expect(at(19, 30)).toBe("night");
});
