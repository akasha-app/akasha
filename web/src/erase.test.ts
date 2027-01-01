import { expect, test } from "bun:test";
import { groupIds, part } from "./erase.ts";

test("what holds a text is told by what it is, and leads there", () => {
  expect(part("inbox:87")).toEqual({
    kind: "Arrived",
    name: "87",
    page: "inbox",
  });
  expect(part("gate:call:12").page).toBe("sent");
  expect(part("gate:event:a1").page).toBeUndefined();
  expect(part("file:work/a:b.md").name).toBe("work/a:b.md");
  // One of a later version is shown rather than left out.
  expect(part("else:1").name).toBe("else:1");
});

test("no thing is lost where they are set apart", () => {
  const ids = ["run:1", "cortex:c7", "run:2"];
  expect(groupIds(ids).map((group) => group.ids)).toEqual([
    ["run:1", "run:2"],
    ["cortex:c7"],
  ]);
});
