import { expect, test } from "bun:test";
import { isOurs, isReport, movedTo } from "./address.ts";

test("what is no page is left to the server", () => {
  expect(isOurs("/")).toBe(true);
  expect(isOurs("/tasks/4?closed#end")).toBe(true);
  expect(isOurs("/diary/2027-01-02")).toBe(true);
  expect(isOurs("/archive?q=kiln")).toBe(true);
  expect(isOurs("/logout")).toBe(false);
  expect(isOurs("/accounts-of-others")).toBe(false);
});

test("an address of before leads to the page of today", () => {
  expect(movedTo("/more")).toBe("/settings");
  expect(movedTo("/more/")).toBe("/settings");
  expect(movedTo("/ledger", "?call=a%2Fb")).toBe("/sent/a%2Fb");
  expect(movedTo("/ledger")).toBeUndefined();
  expect(movedTo("/wait/brief-5")).toBe("/report/5");
  expect(movedTo("/wait/act-a1")).toBeUndefined();
  expect(movedTo("/tasks")).toBeUndefined();
});

test("a question stands in the report", () => {
  expect(isReport("/")).toBe(true);
  expect(isReport("/wait/12")).toBe(true);
  expect(isReport("/waiting")).toBe(false);
  expect(isReport("/tasks")).toBe(false);
});
