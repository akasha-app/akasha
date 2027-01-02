import { expect, test } from "bun:test";
import { partAt, settings } from "./places.ts";

test("every part of the settings is the one its own address shows", () => {
  for (const { to } of settings) {
    const [page = "", one] = to.split("/").slice(1);
    expect(partAt(page, one)).toBe(to);
  }
});

test("the settings open at their first part", () => {
  expect(partAt("settings")).toBe(settings[0]?.to);
});

test("one rule is a part of the rules, and the files of the models", () => {
  expect(partAt("rules", "a1")).toBe("/rules");
  expect(partAt("settings", "files")).toBe("/settings/models");
});

test("what is no part of the settings is none", () => {
  expect(partAt("tasks")).toBeUndefined();
  expect(settings.map(({ to }) => to)).not.toContain(
    partAt("settings", "nothing"),
  );
});
