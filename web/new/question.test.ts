import { expect, test } from "bun:test";
import { questionOf } from "./question.ts";

test("the question is told apart from what it rests on", () => {
  const { question, grounds } = questionOf(
    "No box is large enough. What shall I do?\n\nThe shop has two.\n\nIt shuts at five.",
  );
  expect(question).toBe("No box is large enough. What shall I do?");
  expect(grounds).toBe("The shop has two.\n\nIt shuts at five.");
});

test("a question that comes last is found, and nothing of the text is lost", () => {
  const all = questionOf("箱がありません。\n\nどうしますか？");
  expect(all).toEqual({
    question: "どうしますか？",
    grounds: "箱がありません。",
  });
});

test("a text that asks nothing begins with what is the strongest", () => {
  expect(questionOf("Tell me the size.\n\nAny will do.").question).toBe(
    "Tell me the size.",
  );
});
