import { expect, test } from "bun:test";
import type { Item, Task } from "../src/records.ts";
import { groupsOf, headOf, isPlanted, markOfTask } from "./things.ts";

const item = (over: Partial<Item>) =>
  ({
    service: "slack",
    thing: null,
    who: "Mashiro",
    person: false,
    text: "Where is the key?",
    planted: null,
    ...over,
  }) as Item;
const task = (over: Partial<Task>) =>
  ({ id: 1, state: "due", question: null, answer: null, ...over }) as Task;

test("what somebody said is called by who said it, as its words stand below", () => {
  expect(headOf(item({}))).toBe("From Mashiro");
  expect(headOf(item({ person: true }))).toBe("From you");
});

test("what has a name of its own keeps it, and so does a note", () => {
  expect(headOf(item({ thing: "Mend the page" }))).toBe("Mend the page");
  const note = item({ service: null, who: null });
  expect(headOf({ ...note, entity: "shelf.md" })).toBe("shelf.md");
});

test("a doubt whose reason was erased is still one", () => {
  expect(isPlanted(item({ planted: "" }))).toBe(true);
  expect(isPlanted(item({ planted: null }))).toBe(false);
});

test("a task whose question is open waits for the person, whatever its time says", () => {
  const open = task({ question: "Matte?" });
  const [group] = groupsOf([open, task({ id: 2, state: "later" })]);
  expect(group?.of.map(({ id }) => id)).toEqual([1]);
  expect(group?.name).toBe("Waits for your answer");
  expect(markOfTask(open)[0]).toBe("you");
});

test("one that was answered or is over does not", () => {
  expect(markOfTask(task({ question: "Matte?", answer: "Yes" }))[0]).toBe(
    "news",
  );
  expect(markOfTask(task({ question: "Matte?", state: "done" }))[0]).toBe("ok");
});
