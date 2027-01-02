import { expect, test } from "bun:test";
import { withoutRemarks } from "./remarks.ts";

test("the remarks of a text are taken out and told", () => {
  const taken: string[] = [];
  expect(
    withoutRemarks("The kiln <!-- a --> is <!--\nb --> cold", (one) =>
      taken.push(one),
    ),
  ).toBe("The kiln   is   cold");
  expect(taken).toEqual(["<!-- a -->", "<!--\nb -->"]);
});

test("a remark without an end is left to be read", () => {
  expect(withoutRemarks("warm <!-- and the rest")).toBe(
    "warm <!-- and the rest",
  );
  expect(withoutRemarks("<!-->")).toBe("<!-->");
});
