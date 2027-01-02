import { expect, test } from "bun:test";
import { heardAs } from "./heard.ts";

test("a frame is heard when it says one of the things it can", () => {
  for (const said of [{ says: "ready" }, { says: "height", height: 120 }])
    expect(heardAs(said)).toEqual(said as ReturnType<typeof heardAs>);
});

test("anything else a frame says is not heard", () => {
  for (const said of [
    undefined,
    null,
    "ready",
    {},
    { says: "toString" },
    { says: "go", to: "/erase" },
    { says: "ready", more: 1 },
    { says: "height" },
    { says: "height", height: "120" },
    { says: "height", height: 120, to: "/erase" },
    { says: "height", other: 120 },
  ])
    expect(heardAs(said)).toBeUndefined();
});
