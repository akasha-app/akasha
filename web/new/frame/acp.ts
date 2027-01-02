import type { SessionUpdate, ToolKind } from "@adroit-app/chat-core";
import { t } from "../../src/language.ts";
import type { Entry } from "../../src/records.ts";
import { withShapes } from "../hidden.ts";

// The Journal keeps what an agent told over ACP in a form of its own. Here it
// is told again in the words of ACP, which is all that <adroit-chat> takes.

const word = (value: unknown) => (typeof value === "string" ? value : "");
/** For what the chat shows as it is. */
const shown = (value: unknown) => withShapes(word(value));
/** The same for a value of any form, as the chat shows its names too. */
function shownIn(value: unknown): unknown {
  if (typeof value === "string") return withShapes(value);
  if (Array.isArray(value)) return value.map(shownIn);
  if (typeof value !== "object" || !value) return value;
  const shown = new Map<string, unknown>();
  for (const [key, one] of Object.entries(value)) {
    let name = withShapes(key);
    // Two that differ in such letters alone may not hide one another.
    while (shown.has(name)) name += "*";
    shown.set(name, shownIn(one));
  }
  return Object.fromEntries(shown);
}

/** More backquotes than the text holds in a row, so that it cannot end them. */
function asTyped(written: string) {
  const text = withShapes(written);
  const longest = Math.max(
    0,
    ...(text.match(/`+/g) ?? []).map((n) => n.length),
  );
  const fence = "`".repeat(Math.max(3, longest + 1));
  return `${fence}text\n${text}\n${fence}`;
}

const kinds = new Set(
  "read edit delete move search execute think fetch switch_mode other".split(
    " ",
  ),
);
const isKind = (kind: unknown): kind is ToolKind =>
  typeof kind === "string" && kinds.has(kind);

type Status = "in_progress" | "completed" | "failed";

/** Tells of the entries that are new, and of those that went on since: what an
 * agent says is kept while it still speaks, in the same entry. */
export function listener() {
  const heard = new Map<number, string>();
  return (entries: Entry[]) =>
    entries.filter((entry) => {
      const now = JSON.stringify(entry);
      if (heard.get(entry.n) === now) return false;
      heard.set(entry.n, now);
      return true;
    });
}

/** Tells one run entry by entry. `isWhole` says whether a text still shows
 * every word once it is drawn. What does not is followed by its source. */
export function translator(
  isWhole: (entry: Entry, text: string) => boolean,
  isRaw = false,
) {
  /** The tools by the entry that tells of each, and those still at work. */
  const tools = new Map<number, { id: string; startedAt: number }>();
  const open = new Set<number>();

  const tool = (
    toolCallId: string,
    status: Status | undefined,
    more: {
      title?: string;
      kind?: ToolKind;
      rawInput?: unknown;
      rawOutput?: unknown;
      _meta?: Record<string, unknown>;
    },
  ): SessionUpdate => ({
    sessionUpdate: "tool_call_update",
    toolCallId,
    ...(status && { status }),
    ...more,
  });

  /** The tool a result is of. Nothing where the Journal does not tell. */
  const taken = (call: unknown) => {
    const only = open.size === 1 ? [...open][0] : undefined;
    const key = typeof call === "number" ? call : only;
    const of = key === undefined ? undefined : tools.get(key);
    if (key !== undefined) open.delete(key);
    return of;
  };

  return (entry: Entry): SessionUpdate[] => {
    const { n, at, kind, body } = entry;
    const id = `${kind}-${n}`;
    const text = word(body.text);
    const time = Date.parse(at);
    // Without these the chat takes the moment of looking for that of happening.
    const times = (acpAdapter: {
      at?: number;
      startedAt?: number;
      endedAt?: number;
    }) => ({ _meta: { acpAdapter } });
    const drawn = () => {
      if (isRaw) return asTyped(text);
      if (isWhole(entry, text)) return text;
      const note = t("As it was written:", "原文：");
      return `${text}\n\n${note}\n\n${asTyped(text)}`;
    };
    const content = () => [{ type: "text" as const, text: drawn() }];
    switch (kind) {
      case "prompt":
        return [
          {
            sessionUpdate: "user_message",
            messageId: id,
            content: content(),
            ...times({ at: time }),
          },
        ];
      case "thought":
      case "message": {
        const said = {
          messageId: id,
          content: content(),
          ...times({ startedAt: time, endedAt: time }),
        };
        return kind === "thought"
          ? [{ sessionUpdate: "agent_thought", ...said }]
          : [{ sessionUpdate: "agent_message", ...said }];
      }
      case "plan":
        return [
          {
            sessionUpdate: "plan_update",
            plan: {
              type: "items",
              planId: "plan",
              entries: Array.isArray(body.entries) ? body.entries : [],
            },
          },
        ];
      case "tool": {
        // An agent can name a tool anew while it works, or when it is done.
        const isNew = !tools.has(n);
        if (isNew) {
          tools.set(n, { id, startedAt: time });
          open.add(n);
        }
        return [
          tool(id, isNew ? "in_progress" : undefined, {
            title: shown(body.title),
            kind: isKind(body.kind) ? body.kind : "other",
            rawInput: shownIn(body.input),
            ...(isNew && times({ startedAt: time })),
          }),
        ];
      }
      case "result": {
        const of = taken(body.call);
        const status = body.status === "failed" ? "failed" : "completed";
        const rawOutput = shown(body.output);
        if (of)
          return [
            tool(of.id, status, {
              rawOutput,
              ...times({ startedAt: of.startedAt, endedAt: time }),
            }),
          ];
        const title = t(
          "A result. Which tool gave it was not recorded.",
          "結果（どの道具のものかは記録されていません）",
        );
        return [tool(id, status, { title, kind: "other", rawOutput })];
      }
      case "permission": {
        const isAllowed = body.allowed === true;
        // A run of the secretary has these two, the crew the name of a choice.
        const answer = shown(body.answer).replace(/^(allowed|refused)$/, "");
        const how = answer && t(` (${answer})`, `（${answer}）`);
        const title = isAllowed
          ? t(
              `Allowed${how}: ${shown(body.what)}`,
              `許した${how}：${shown(body.what)}`,
            )
          : t(
              `Refused${how}: ${shown(body.what)}`,
              `断った${how}：${shown(body.what)}`,
            );
        return [
          tool(id, isAllowed ? "completed" : "failed", {
            title,
            kind: "other",
          }),
        ];
      }
      case "host":
        return [
          tool(id, "failed", {
            title: t(
              `Not let through: ${shown(body.host)}`,
              `通さなかった先：${shown(body.host)}`,
            ),
            kind: "fetch",
          }),
        ];
      case "usage": {
        const [amount, currency] = Array.isArray(body.cost) ? body.cost : [];
        return [
          {
            sessionUpdate: "usage_update",
            used: Number(body.used) || 0,
            size: Number(body.size) || 0,
            ...(typeof amount === "number" && {
              cost: { amount, currency: word(currency) },
            }),
          },
        ];
      }
      case "end": {
        const unfinished = [...tools].flatMap(([n, { id, startedAt }]) =>
          open.has(n)
            ? [tool(id, "failed", times({ startedAt, endedAt: time }))]
            : [],
        );
        open.clear();
        const error = shown(body.error);
        if (error)
          unfinished.push(
            tool(id, "failed", {
              title: t(`It ended: ${error}`, `終わったわけ：${error}`),
              kind: "other",
            }),
          );
        return [
          ...unfinished,
          {
            sessionUpdate: "state_update",
            state: "idle",
            stopReason: "end_turn",
            ...times({ at: time }),
          },
        ];
      }
      default:
        return [
          tool(id, "completed", {
            title: kind,
            kind: "other",
            rawInput: shownIn(body),
          }),
        ];
    }
  };
}
