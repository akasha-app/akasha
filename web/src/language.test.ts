import { expect, test } from "bun:test";
import { span, spoken, t, time } from "./language.ts";

test("who reads Japanese gets it, and everybody else English", () => {
  const words = (tag: string) => t("Now", "いま", tag);
  expect(["ja", "ja-JP", "JA"].map(words)).toEqual(["いま", "いま", "いま"]);
  expect(["en", "jam", "fr-CA"].map(words)).toEqual(["Now", "Now", "Now"]);
});

test("the page is marked with the language its words stand in", () => {
  expect(["ja", "ja-JP"].map(spoken)).toEqual(["ja", "ja"]);
  expect(["en-GB", "fr", "x-ours"].map(spoken)).toEqual(["en", "en", "en"]);
});

test("a time of another day is told with its day", () => {
  const now = new Date(2027, 0, 5, 14, 0);
  const told = (...at: [number, number, number, number, number]) =>
    time(new Date(...at).toISOString(), now, "ja");
  expect(told(2027, 0, 5, 9, 5)).toBe("9:05");
  expect(told(2027, 0, 4, 9, 5)).toBe("1月4日 9:05");
});

test("a time is told whatever language the settings name", () => {
  const now = new Date(2027, 0, 5, 14, 0);
  const at = new Date(2027, 0, 5, 9, 5).toISOString();
  for (const tag of ["x-ours", "i-klingon", "fr"])
    expect(time(at, now, tag)).toBe("09:05");
});

test("how long it goes on is told in minutes and hours", () => {
  const told = (to: string) => span("2027-01-05T09:00:00Z", new Date(to), "ja");
  expect(told("2027-01-05T09:00:40Z")).toBe("始まったばかり");
  expect(told("2027-01-05T09:12:59Z")).toBe("12分");
  expect(told("2027-01-05T11:05:00Z")).toBe("2時間5分");
  expect(told("2027-01-05T08:59:00Z")).toBe("始まったばかり");
});
