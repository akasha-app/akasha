import { expect, test } from "bun:test";
import { byDay } from "./language.ts";
import {
  askedFor,
  askedStates,
  begunFor,
  type Call,
  callTitle,
  checkWords,
  deadline,
  decidedWords,
  type Entry,
  groupTasks,
  type Item,
  isUnanswered,
  itemChoices,
  itemLine,
  itemTitle,
  showEntry,
  type Task,
  taskLine,
} from "./records.ts";

const item = (with_: Partial<Item>) =>
  ({
    source: "gate",
    entity: "studio/C1",
    service: "slack",
    account: "studio",
    state: "unread",
    thing: null,
    text: "",
    ...with_,
  }) as Item;

test("who let an action out is told in words", () => {
  const person = (yes: boolean, changed: boolean) =>
    decidedWords({ by: "person", yes, changed });
  expect(decidedWords({ by: "class" })).toBe("Only you can see it");
  expect(person(true, false)).toBe("You agreed");
  expect(person(true, true)).toBe("You agreed, with a text of your own");
  expect(person(false, false)).toBe("You said no");
  expect(decidedWords(null)).toBe("");
});

test("an action without words of its own is shown by its name", () => {
  const call = (service: string, tool: string, targets: string[]) =>
    callTitle({ service, tool, targets, account: "hub" } as unknown as Call);
  expect(call("slack", "message.post", ["#proofs"])).toBe("Post to #proofs");
  expect(call("slack", "message.post", [])).toBe("message.post at hub");
  expect(call("mcp", "burn", ["Attic"])).toBe("burn at hub: Attic");
});

test("what arrived is called by who said what, or by the thing it is about", () => {
  const said = item({ who: "mika", text: "Is it dry?\nAll of it?" });
  expect(itemTitle(said)).toBe("mika: Is it dry?");
  const changed = item({ thing: "press#12", who: "mika", what: "commented" });
  expect(itemTitle(changed)).toBe("press#12");
  expect(itemLine(changed)).toBe("New · studio · mika commented");
  const begun = item({ thing: "Bowls", what: "created", cut: true });
  expect(itemLine(begun)).toBe(
    "New · studio · created · only its beginning came",
  );
  const note = item({ service: null, entity: "Paper", source: "notes" });
  expect(itemTitle(note)).toBe("Paper");
});

test("what was not checked is told quietly and is not called a doubt", () => {
  const said = item({ who: "mika", text: "Is it dry?" });
  expect(checkWords(said)).toBe("");
  expect(itemLine({ ...said, unchecked: "failed" })).toBe(
    "New · studio · not checked",
  );
  const failed = checkWords({ ...said, unchecked: "failed" });
  expect(failed).toContain("could not be checked");
  expect(failed).toContain("says nothing against it");
  const unknown = { ...said, unchecked: "unknown" as const };
  expect(itemLine(unknown)).toBe(itemLine(said));
  expect(checkWords(unknown)).not.toBe("");
  // The settings tell it once, and not each item.
  const unset = { ...said, unchecked: "unset" as const };
  expect(itemLine(unset)).toBe(itemLine(said));
  expect(checkWords(unset)).toBe("");
});

test("why something may be written to mislead the secretary is told", () => {
  const told = (planted: string) => checkWords(item({ planted }));
  expect(told("It gives orders")).toContain("It gives orders");
  expect(told("")).toContain("may be written to mislead");
});

test("an address names the states of the Inbox to see", () => {
  expect(askedStates("skipped")).toBe("skipped");
  expect(askedStates("skipped,given_up")).toBe("skipped,given_up");
  expect(askedStates("skipped,toString,nonsense")).toBe("skipped");
  for (const all of [undefined, "", "nonsense"])
    expect(askedStates(all)).toBe("");
});

test("what the Inbox is narrowed to is always among the choices", () => {
  const usual = itemChoices("");
  expect(itemChoices("done")).toEqual(usual);
  expect(itemChoices("skipped,given_up")).toEqual(usual);
  expect(itemChoices("skipped")).toEqual([
    ...usual,
    ["skipped", "Only: Skipped"],
  ]);
});

test("every task is in one group, and no group is empty", () => {
  const states = "due asking held later parked done dropped".split(" ");
  const tasks = states.map((state, id) => ({ id, state }) as unknown as Task);
  const groups = groupTasks(tasks);
  expect(groups.flatMap((group) => group.of).length).toBe(tasks.length);
  expect(groupTasks(tasks.slice(1, 2)).length).toBe(1);
});

test("until when something is of use is told with the reason", () => {
  expect(deadline({ until: null, because: null })).toBeNull();
  const words = deadline({
    until: "2027-01-05T17:00:00",
    because: "The courier leaves",
  });
  expect(words).toContain("17:00");
  expect(words).toContain("The courier leaves");
});

test("a question waits for its answer whatever else its task is at", () => {
  const task = (state: string, answer: string | null) =>
    ({ state, question: "Blue?", answer, next: "Order" }) as unknown as Task;
  for (const state of ["asking", "due", "held"]) {
    expect(isUnanswered(task(state, null))).toBe(true);
    expect(taskLine(task(state, null))).toBe("Blue?");
  }
  expect(isUnanswered(task("due", "Yes"))).toBe(false);
  expect(taskLine(task("due", "Yes"))).toBe("Order");
  expect(isUnanswered(task("dropped", null))).toBe(false);
});

test("what went wrong in a run is marked", () => {
  const show = (kind: string, body: object) =>
    showEntry({ kind, body } as Entry);
  expect(show("permission", { allowed: false, what: "rm" }).bad).toBe(true);
  expect(show("permission", { allowed: true, what: "ls" }).bad).toBe(false);
  expect(show("host", { host: "example.com" }).bad).toBe(true);
  const long = show("result", { status: "completed", output: "one\ntwo" });
  expect([long.words, long.more, long.bad]).toEqual(["one", "one\ntwo", false]);
  const tool = show("tool", { title: "Read", input: { path: "a.md" } });
  expect(tool.more).toContain("a.md");
});

test("a list is set apart by the day", () => {
  const now = new Date("2027-01-05T12:00:00");
  const all = [
    "2027-01-05T09:00:00",
    "2027-01-04T23:00:00",
    "2026-12-30T08:00:00",
    "2027-01-05T08:00:00",
  ];
  const days = byDay(all, (at) => at, now);
  expect(days.map((day) => day.name)).toEqual([
    "Today",
    "Yesterday",
    "December 30, 2026",
  ]);
  expect(days[0]?.of.length).toBe(2);
});

test("an answer leaves what a part asks the same, and another question does not", () => {
  const question = "What about those who were away?";
  const part = {
    id: "1",
    ask: "Rin",
    choices: [],
    advised: null,
    answer: null,
  };
  const before = askedFor(question, part);
  expect(askedFor(question, { ...part, answer: "Money back" })).toBe(before);
  expect(askedFor(question, { ...part, ask: "Mika" })).not.toBe(before);
  expect(askedFor("Who pays?", part)).not.toBe(before);
});

test("what was written before a question had parts is kept to be looked at", () => {
  const part = (id: string, ask: string, answer: string | null) => {
    return { id, ask, choices: [], advised: null, answer };
  };
  const [itself, more] = [part("1", "Itself", null), part("2", "Again?", null)];
  const begun = begunFor("Matte", [itself, more]);
  expect(begun["1"]?.text).toBe("Matte");
  expect(begun["1"]?.asked).not.toBe(askedFor("Matte?", itself));
  expect(Object.keys(begun)).toEqual(["1"]);
  const answered = { ...itself, answer: "Gloss" };
  expect(begunFor("Matte", [answered, more])["2"]?.text).toBe("Matte");
  expect(begunFor(" ", [itself, more])).toEqual({});
});
