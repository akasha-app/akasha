import { expect, test } from "bun:test";
import type { Action, Wait } from "../src/desk.ts";
import { pickOf, replyTo } from "./picks.ts";

const action = (ref: string) =>
  ({
    id: ref.split("@")[0] ?? "",
    ref,
    caller: { is: "secretary" },
    subject: "task-1",
    unseen: [],
    service: "slack",
    account: "studio",
    action: "message.post",
    target: { id: "C1", name: "#proofs" },
  }) as Partial<Action> as Action;
const act = (...refs: string[]): Wait & { kind: "act" } => ({
  kind: "act",
  id: "act-a1",
  at: "",
  actions: refs.map(action),
});
const none = () => undefined;

test("of several actions each goes or is dropped by itself", () => {
  const reply = replyTo(
    act("a1@1", "a2@1", "a3@1"),
    ({ key }) => ({ a1: "send", a2: "drop" })[key],
    ({ id }) => (id === "a1" || id === "a2" ? "Mine" : undefined),
  );
  expect(reply?.steps.map(({ fields }) => fields)).toEqual([
    [
      ["do", "send"],
      ["ref", "a1@1"],
      ["text:a1@1", "Mine"],
    ],
    [
      ["do", "drop"],
      ["ref", "a2@1"],
    ],
  ]);
});

test("nothing is sent while nothing is decided", () => {
  expect(replyTo(act("a1@1"), none, none)).toBeUndefined();
});

test("an action that changed has to be decided anew", () => {
  const picks = {
    a1: { of: "a1@1", choice: "send" },
    a2: { of: "a2@1", choice: "send" },
  };
  const reply = replyTo(
    act("a1@2", "a2@1"),
    (part) => pickOf(picks, part),
    none,
  );
  expect(reply?.steps.flatMap(({ fields }) => fields)).toEqual([
    ["do", "send"],
    ["ref", "a2@1"],
  ]);
});
