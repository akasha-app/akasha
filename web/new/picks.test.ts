import { expect, test } from "bun:test";
import type { Action, CrewQuestion, Wait } from "../src/desk.ts";
import type { QuestionPart, Task } from "../src/records.ts";
import { markOf, OWN, type Part, partsOf, pickOf, replyTo } from "./picks.ts";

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
    (key) => (key === "a1" || key === "a2" ? "Mine" : undefined),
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

const question = (over: Partial<Task> = {}): Wait => ({
  kind: "question",
  id: "question-7",
  at: "",
  task: {
    id: 7,
    ref: "7@3",
    wait: "question:7.1",
    question: "Who pays, and when?",
    answer: null,
    parts: [],
    ...over,
  } as Partial<Task & { wait: string }> as Task & { wait: string },
});
const part = (id: string, ask: string, over: Partial<QuestionPart> = {}) => ({
  id,
  ask,
  choices: ["Mika", "We do"],
  advised: null,
  answer: null,
  ...over,
});
const picked =
  (said: Record<string, string>) =>
  ({ key }: Part) =>
    said[key];

test("the parts of a question are answered at once, and the rest stays open", () => {
  const wait = question({ parts: [part("1", "Who"), part("2", "When")] });
  const reply = replyTo(
    wait,
    picked({ "question-7 1": "Mika", "question-7 2": OWN }),
    (key) => (key === "question-7 2" ? " On Friday " : undefined),
  );
  expect(reply?.steps.map(({ path, fields }) => [path, fields])).toEqual([
    [
      "/tasks",
      [
        ["do", "answer"],
        ["task", "7@3"],
        ["part", "1"],
        ["answer", "Mika"],
        ["part", "2"],
        ["answer", "On Friday"],
      ],
    ],
  ]);
  expect(reply?.isWhole).toBe(true);
  const half = replyTo(wait, picked({ "question-7 1": "Mika" }), none);
  expect(half?.isWhole).toBe(false);
});

test("a question without parts takes words, and not empty ones", () => {
  const own = (words: string) => () => words;
  const chosen = picked({ "question-7": OWN });
  expect(replyTo(question(), chosen, own("  "))).toBeUndefined();
  const reply = replyTo(question(), chosen, own("Next week"));
  expect(reply?.steps[0]?.fields.at(-1)).toEqual(["answer", "Next week"]);
});

test("a part that has its answer is not asked", () => {
  const parts = [part("1", "Who", { answer: "Mika" }), part("2", "When")];
  expect(partsOf(question({ parts })).map(({ id }) => id)).toEqual(["2"]);
});

test("an answer to a question is none to the one that came in its place", () => {
  const wait = (ask: string, choices: string[]) =>
    question({ parts: [part("1", ask, { choices })] });
  const [before] = partsOf(wait("Who", ["Mika", "We do"]));
  if (!before) throw new Error("no part");
  const picks = { [before.key]: { of: before.of, choice: "Mika" } };
  const now = (one: Wait) => partsOf(one).map((part) => pickOf(picks, part));
  expect(now(wait("Who", ["Mika", "We do"]))).toEqual(["Mika"]);
  expect(now(wait("Who not", ["Mika", "We do"]))).toEqual([undefined]);
  expect(now(wait("Who", ["Mika"]))).toEqual([undefined]);
});

test("what was written before a question had parts stands at the first open one", () => {
  const parts = [part("1", "Who", { answer: "Mika" }), part("2", "When")];
  const [whole] = partsOf(question());
  expect(partsOf(question({ parts }))[0]?.before).toBe(whole?.key);
});

test("what the secretary would take is marked and not chosen", () => {
  const wait = question({ parts: [part("1", "Who", { advised: "Mika" })] });
  const [of] = partsOf(wait);
  expect(of?.choices.map(({ isAdvised }) => isAdvised)).toEqual([true, false]);
  expect(replyTo(wait, none, none)).toBeUndefined();
});

test("the crew gets the answer that was chosen", () => {
  const wait: Wait = {
    kind: "crew",
    id: "crew-4",
    at: "",
    question: {
      id: 4,
      options: [
        { id: "once", name: "Yes", allows: true },
        { id: "no", name: "No", allows: false },
      ],
    } as Partial<CrewQuestion> as CrewQuestion,
  };
  const reply = replyTo(wait, picked({ "crew-4": "no" }), none);
  expect(reply?.steps[0]?.fields).toEqual([
    ["do", "answer"],
    ["question", "4"],
    ["choice", "no"],
  ]);
});

test("what is asked has another mark once it says something else", () => {
  const news = (mark: string): Wait => ({
    kind: "news",
    id: "news",
    at: "",
    news: { rules: { mark, rules: [] }, policy: null, forgotten: null },
  });
  expect(markOf(news("1"))).not.toBe(markOf(news("2")));
  expect(markOf(act("a1@1"))).not.toBe(markOf(act("a1@2")));
  expect(markOf(act("a1@1"))).toBe(markOf(act("a1@1")));
});
