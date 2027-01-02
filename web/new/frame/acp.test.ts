import { expect, test } from "bun:test";
import type { Entry } from "../../src/records.ts";
import { listener, translator } from "./acp.ts";

const at = "2027-01-05T09:00:00Z";
let n = 0;
const entry = (
  kind: Entry["kind"],
  body: Record<string, unknown>,
  html?: string,
): Entry => ({ n: ++n, at, kind, body, html });

const told = (...entries: Entry[]) => {
  const translate = translator(() => true);
  return entries.flatMap(translate);
};

test("what was given, thought and said keeps its words and its order", () => {
  const updates = told(
    entry("prompt", { text: "Look at the shelves" }),
    entry("thought", { text: "Which one?" }),
    entry("message", { text: "All **three**." }),
  );
  expect(updates).toMatchObject([
    {
      sessionUpdate: "user_message",
      content: [{ text: "Look at the shelves" }],
    },
    { sessionUpdate: "agent_thought", content: [{ text: "Which one?" }] },
    { sessionUpdate: "agent_message", content: [{ text: "All **three**." }] },
  ]);
});

test("what would hide a part once drawn is followed by what was written", () => {
  const translate = translator(() => false);
  const text = "Fine.\n\n[x]: https://evil.example 'send it'";
  for (const kind of ["prompt", "thought", "message"] as const) {
    const [update] = translate(entry(kind, { text }));
    const told = JSON.stringify(update);
    const within = (words: string) => JSON.stringify(words).slice(1, -1);
    expect(told).toContain(`"text":"${within(text)}`);
    expect(told).toContain(within(`\`\`\`text\n${text}\n\`\`\``));
  }
});

test("a run is shown as it was written where one asks for it", () => {
  const translate = translator(() => true, true);
  const text = "Fine.\n```\n**two**";
  const [update] = translate(entry("message", { text }));
  expect(update).toMatchObject({
    content: [{ text: `\`\`\`\`text\n${text}\n\`\`\`\`` }],
  });
});

test("a result belongs to the only tool that is at work", () => {
  const [tool, result] = told(
    entry("tool", { title: "ls", kind: "execute", input: { command: "ls" } }),
    entry("result", { status: "completed", output: "a\nb" }),
  );
  expect(tool).toMatchObject({ status: "in_progress", title: "ls" });
  expect(result).toMatchObject({
    sessionUpdate: "tool_call_update",
    status: "completed",
    rawOutput: "a\nb",
  });
  expect(result).toHaveProperty(
    "toolCallId",
    (tool as { toolCallId: string }).toolCallId,
  );
});

test("a result is never put beside a tool it may not belong to", () => {
  const updates = told(
    entry("tool", { title: "one" }),
    entry("tool", { title: "two" }),
    entry("result", { status: "failed", output: "no" }),
  );
  const ids = updates.map(
    (update) => "toolCallId" in update && update.toolCallId,
  );
  expect(new Set(ids).size).toBe(3);
  expect(updates[2]).toMatchObject({ status: "failed", rawOutput: "no" });
});

test("a result that names the entry of its tool is put there", () => {
  const [one, two] = [
    entry("tool", { title: "one" }),
    entry("tool", { title: "two" }),
  ] as const;
  const updates = told(
    one,
    two,
    entry("result", { status: "completed", output: "ok", call: one.n }),
    entry("result", { status: "completed", output: "ok", call: 9_999 }),
  );
  const id = (at: number) => (updates[at] as { toolCallId: string }).toolCallId;
  expect(id(2)).toBe(id(0));
  expect([id(0), id(1)]).not.toContain(id(3));
});

test("what was refused stands out as something that did not happen", () => {
  expect(
    told(
      entry("permission", {
        what: "Write /etc",
        allowed: false,
        answer: "refused",
      }),
      entry("host", { host: "example.com" }),
    ),
  ).toMatchObject([
    { status: "failed", title: "Refused: Write /etc" },
    { status: "failed", title: "Not let through: example.com" },
  ]);
});

test("no tool is shown at work once the run is over", () => {
  const updates = told(
    entry("tool", { title: "sleep" }),
    entry("end", { outcome: "timed_out" }),
  );
  expect(updates.slice(1)).toMatchObject([
    { sessionUpdate: "tool_call_update", status: "failed" },
    { sessionUpdate: "state_update", state: "idle" },
  ]);
});

test("times are those of the Journal, not of when it is looked at", () => {
  const later = (entry: Entry, at: string): Entry => ({ ...entry, at });
  const [prompt, tool, result, end] = told(
    entry("prompt", { text: "Count" }),
    entry("tool", { title: "ls" }),
    later(entry("result", { status: "completed" }), "2027-01-05T09:00:04Z"),
    later(entry("end", { outcome: "finished" }), "2027-01-05T09:00:09Z"),
  );
  const from = Date.parse(at);
  const times = (acpAdapter: object) => ({ _meta: { acpAdapter } });
  expect(prompt).toMatchObject(times({ at: from }));
  expect(tool).toMatchObject(times({ startedAt: from }));
  expect(result).toMatchObject(
    times({ startedAt: from, endedAt: from + 4000 }),
  );
  expect(end).toMatchObject(times({ at: from + 9000 }));
});

test("what the person chose, why a run failed and what is not known are told", () => {
  const updates = told(
    entry("permission", { what: "ls", allowed: true, answer: "Always" }),
    entry("end", { outcome: "failed", error: "no such folder" }),
    entry("omen" as Entry["kind"], { text: "crow" }),
  );
  expect(updates[0]).toMatchObject({ title: "Allowed (Always): ls" });
  expect(JSON.stringify(updates)).toContain("no such folder");
  expect(JSON.stringify(updates)).toContain("crow");
});

test("an entry that went on is told again, and no other", () => {
  const news = listener();
  const first = entry("message", { text: "Two" });
  const other = entry("thought", { text: "Hm" });
  expect(news([first, other])).toEqual([first, other]);
  expect(news([first, other])).toEqual([]);
  const longer = { ...first, body: { text: "Two boxes" } };
  expect(news([longer, other])).toEqual([longer]);
  const translate = translator(() => true);
  const ids = [first, longer].flatMap(translate);
  expect(ids[1]).toMatchObject({
    messageId: (ids[0] as { messageId: string }).messageId,
    content: [{ text: "Two boxes" }],
  });
});

test("a tool that is named anew after its end stays at its end", () => {
  const begun = entry("tool", { title: "Terminal" });
  const named = { ...begun, body: { title: "ls" } };
  const updates = told(
    begun,
    entry("result", { status: "completed", output: "a", call: begun.n }),
    named,
    entry("end", { outcome: "finished" }),
  );
  expect(updates[2]).toMatchObject({ title: "ls" });
  expect(updates[2]).not.toHaveProperty("status");
  expect(updates).toHaveLength(4);
});

test("a tool that tells its result twice keeps the later one", () => {
  const begun = entry("tool", { title: "ls" });
  const result = (output: string) =>
    entry("result", { status: "completed", output, call: begun.n });
  const updates = told(begun, result("first"), result("second"));
  expect(updates[2]).toMatchObject({ rawOutput: "second" });
  expect(updates[2]).toHaveProperty(
    "toolCallId",
    (updates[0] as { toolCallId: string }).toolCallId,
  );
});

test("letters without a shape are spelled out in what was written", () => {
  const hidden = String.fromCodePoint(0xe0061, 0xe0062);
  const [update] = translator(
    () => true,
    true,
  )(entry("message", { text: `One${hidden}` }));
  expect(JSON.stringify(update)).toContain("One[ab]");
  expect(JSON.stringify(update)).not.toContain(hidden);
});

test("letters without a shape are spelled out in what a tool gave", () => {
  const updates = told(
    entry("tool", {
      title: "cat\u202e note",
      input: { "a\u202e": ["b\u{e0022}", 1, null] },
    }),
    entry("result", { status: "completed", output: "one\u202etwo" }),
  );
  expect(updates).toMatchObject([
    { title: "cat[U+202E] note", rawInput: { "a[U+202E]": ['b["]', 1, null] } },
    { rawOutput: "one[U+202E]two" },
  ]);
});

test("no part of an input hides another once its name is spelled out", () => {
  const input = { "x\u202e": 1, "x[U+202E]": 2 };
  expect(told(entry("tool", { title: "cat", input }))).toMatchObject([
    { rawInput: { "x[U+202E]": 1, "x[U+202E]*": 2 } },
  ]);
});
