import { expect, test } from "bun:test";
import type { Action } from "../src/desk.ts";
import { isHeavy } from "./calls.ts";

const action = (over: Partial<Action>) =>
  ({
    service: "slack",
    action: "message.post",
    class: "reaching",
    can_be_undone: false,
    ...over,
  }) as Action;

test("a post that cannot be taken back is nothing out of the ordinary", () => {
  expect(isHeavy(action({}))).toBe(false);
  expect(isHeavy(action({ service: "github", action: "comment.post" }))).toBe(
    false,
  );
});

test("what is lost for good stands out, and so does what nobody knows", () => {
  expect(isHeavy(action({ action: "message.remove" }))).toBe(true);
  expect(isHeavy(action({ service: "shop", action: "message.post" }))).toBe(
    true,
  );
  expect(isHeavy(action({ class: "final" }))).toBe(true);
});

test("what can be undone is not heavy, whatever it is called", () => {
  const removal = { action: "message.remove" };
  expect(isHeavy(action({ ...removal, can_be_undone: true }))).toBe(false);
});

test("what nobody knows can be undone is heavy, even where such a thing is ordinary", () => {
  expect(isHeavy(action({ can_be_undone: null }))).toBe(true);
  expect(
    isHeavy(action({ action: "message.remove", can_be_undone: null })),
  ).toBe(true);
  const untold: Partial<Action> = action({});
  delete untold.can_be_undone;
  expect(isHeavy(untold as Action)).toBe(true);
});
