import { t, time } from "./language.ts";
import type { Names, Run } from "./now.ts";
import type { Mark } from "./ui.tsx";

export interface Link {
  to: string;
  host: string;
}

export interface Prose {
  text: string;
  html: string | null;
}

// ---- Tasks

export interface Task {
  id: number;
  /** Names the task as the person saw it. */
  ref: string;
  state: "due" | "asking" | "held" | "later" | "parked" | "done" | "dropped";
  title: string;
  why: string | null;
  next: string | null;
  waits_for: string | null;
  question: string | null;
  answer: string | null;
  /** What the question asks one by one, where it does. */
  parts: QuestionPart[];
  /** Until when an answer is of use, and why. */
  until: string | null;
  because: string | null;
  at: string | null;
  every: { rule: string } | null;
  hold: { by: string | null } | null;
  updated: string;
}

export interface QuestionPart {
  id: string;
  ask: string;
  choices: string[];
  advised: string | null;
  answer: string | null;
}

/** What the person reads before they answer a part, which another question
 * changes and an answer does not. */
export const askedFor = (question: string | null, part: QuestionPart) =>
  JSON.stringify([question, part.ask, part.choices, part.advised]);

/** What was being written to a question before it had parts, for the first that
 * is open. The person has to look at it again, as it may fit another. */
export const begunFor = (
  text: string,
  parts: QuestionPart[],
): Record<string, { text: string; asked: string }> => {
  const open = parts.find((part) => part.answer === null);
  return text.trim() && open ? { [open.id]: { text, asked: "" } } : {};
};

export interface Errand {
  errand: number;
  folder: string;
  about: string | null;
  text: string;
  state: "waiting" | "running" | "ended" | "dropped";
  run: number | null;
  outcome: string | null;
  error: string | null;
  stopped: boolean;
  updated: string;
}

export interface Noted {
  at: string;
  event: string;
  by: string | null;
  text: string | null;
  note: string | null;
  before: Record<string, unknown>;
}

export interface OneTask {
  task: Task;
  link: Link | null;
  report: (Prose & { at: string }) | null;
  log: Noted[];
  log_more: boolean;
  run: number | null;
  errands: Errand[];
}

type Told = [mark: Mark, words: () => string];

const taskStates: Record<Task["state"], Told> = {
  due: ["news", () => t("Goes on with the next run", "次の実行で進める")],
  held: ["run", () => t("In work", "進めている")],
  asking: ["you", () => t("Waits for your answer", "あなたの返事待ち")],
  later: ["later", () => t("Comes up later", "日が来たら")],
  parked: ["later", () => t("Waits for something else", "ほかを待っている")],
  done: ["ok", () => t("Done", "終わった")],
  dropped: ["off", () => t("Dropped", "やめた")],
};
export const taskState = (task: Task): [Mark, string] => {
  const [mark, words] = taskStates[task.state] ?? ["news", () => task.state];
  return [mark, words()];
};

export const isClosed = (task: Task) =>
  task.state === "done" || task.state === "dropped";

/** Whether the person has a question to answer. One whose time to look again
 * came, or that a run took up, is in another state than `asking`. */
export const isUnanswered = (task: Task) =>
  !isClosed(task) && task.question !== null && task.answer === null;

/** Until when something of the person is of use, in words. */
export const deadline = (of: {
  until: string | null;
  because: string | null;
}) =>
  of.until &&
  t(
    `Of use until ${time(of.until)}: ${of.because}`,
    `${time(of.until)} まで: ${of.because}`,
  );

/** What a task is at, in one line. */
export const taskLine = (task: Task) =>
  (isUnanswered(task) && task.question) ||
  (task.state === "parked" && task.waits_for) ||
  task.next ||
  taskState(task)[1];

const taskGroups: [() => string, Task["state"][]][] = [
  [() => t("In work", "進めている"), ["held", "due"]],
  [() => t("Waits for your answer", "あなたの返事を待っている"), ["asking"]],
  [() => t("Comes up later", "日が来たら"), ["later"]],
  [() => t("Waits for something else", "ほかを待っている"), ["parked"]],
  [() => t("Done", "終わった"), ["done"]],
  [() => t("Dropped", "やめた"), ["dropped"]],
];
export const groupTasks = (tasks: Task[]) =>
  taskGroups
    .map(([name, states]) => ({
      name: name(),
      of: tasks.filter((task) => states.includes(task.state)),
    }))
    .filter((group) => group.of.length);

const events: Record<string, () => string> = {
  add: () => t("Added", "作った"),
  edit: () => t("Changed", "変えた"),
  comment: () => t("Commented", "書き足した"),
  hold: () => t("Taken up", "取りかかった"),
  release: () => t("Put down", "手を離した"),
  ask: () => t("Asked you", "あなたに聞いた"),
  answer: () => t("Answered", "答えた"),
  done: () => t("Done", "終えた"),
  read: () => t("Report read", "報告を読んだ"),
  told: () => t("Told you", "あなたに知らせた"),
  drop: () => t("Dropped", "やめた"),
  reopen: () => t("Opened again", "もう一度始めた"),
};
export const eventWords = (noted: Noted) =>
  events[noted.event]?.() ?? noted.event;

export const byWords = (by: string | null) =>
  by === "person" ? t("You", "あなた") : (by ?? "");

const errandStates: Record<string, Told> = {
  waiting: ["later", () => t("Waits to start", "始まるのを待っている")],
  running: ["run", () => t("In work", "進めている")],
  dropped: ["off", () => t("Called off", "取りやめた")],
  finished: ["ok", () => t("Done", "終わった")],
  stopped: ["bad", () => t("Stopped", "途中で止まった")],
  timed_out: ["bad", () => t("Took too long", "時間切れ")],
  signed_out: [
    "bad",
    () => t("The agent is signed out", "AI がログアウトしている"),
  ],
  failed: ["bad", () => t("Failed", "失敗した")],
  died: ["bad", () => t("Ended without a word", "途中で落ちた")],
};
export function errandState(errand: Errand): [Mark, string] {
  const code = (errand.state === "ended" && errand.outcome) || errand.state;
  const [mark, words] = errandStates[code] ?? ["off", () => code];
  const more = errand.error
    ? t(` (${errand.error})`, `（${errand.error}）`)
    : "";
  if (errand.stopped && errand.state !== "dropped")
    return ["off", t("Stopped on your behalf", "止めた") + more];
  return [mark, words() + more];
}

// ---- What arrived

export interface Item {
  n: number;
  state:
    | "unread"
    | "now"
    | "later"
    | "kept"
    | "running"
    | "skipped"
    | "done"
    | "given_up";
  why: string | null;
  by: "rule" | "model" | "prefilter" | "person" | null;
  at: string;
  source: string;
  entity: string;
  service: string | null;
  account: string | null;
  place: string | null;
  direct: boolean | null;
  who: string | null;
  person: boolean;
  what: string | null;
  thing: string | null;
  /** Whether only the beginning of the text came. */
  cut: boolean;
  text: string;
  link: Link | null;
  run: number | null;
  task: number | null;
  /** Why it may be written to mislead the secretary. Empty once erased. */
  planted: string | null;
  /** Why nobody knows whether it is. */
  unchecked: "failed" | "unset" | "unknown" | null;
}

export interface OneItem extends Item {
  html: string | null;
  material: string | null;
  said: string | null;
  record: string;
}

const itemStates: Record<Item["state"], Told> = {
  unread: ["news", () => t("New", "新しい")],
  now: ["you", () => t("Next", "すぐ見る")],
  later: ["later", () => t("Later", "あとで")],
  kept: ["later", () => t("With the next message", "次の会話で")],
  running: ["run", () => t("In work", "見ている")],
  skipped: ["off", () => t("Skipped", "見送り")],
  done: ["ok", () => t("Done", "済み")],
  given_up: ["bad", () => t("Given up", "あきらめた")],
};
export const itemState = (item: Item): [Mark, string] => {
  const [mark, words] = itemStates[item.state] ?? ["news", () => item.state];
  // It waits for the secretary, not for the person.
  return [mark === "you" ? "news" : mark, words()];
};

/** Which states each part of the Inbox holds. */
const itemParts: [states: string, name: () => string][] = [
  ["", () => t("All", "すべて")],
  ["unread,now,later,kept,running", () => t("To come", "これから")],
  ["skipped,given_up", () => t("Skipped", "見送り")],
  ["done", () => t("Done", "済み")],
];

/** The states an address asks for. Every one of them where it names none. */
export const askedStates = (asked = "") =>
  asked
    .split(",")
    .filter((state) => Object.hasOwn(itemStates, state))
    .join(",");

/** What the Inbox can be narrowed to. An address can ask for other states than
 * a part holds, which then stand among the parts. */
export function itemChoices(states: string) {
  const parts = itemParts.map(([of, name]): [string, string] => [of, name()]);
  if (parts.some(([of]) => of === states)) return parts;
  const names = states
    .split(",")
    .map((state) => itemStates[state as Item["state"]][1]());
  const only = t(`Only: ${names.join(", ")}`, `${names.join("、")}だけ`);
  return [...parts, [states, only] as [string, string]];
}

const happenings: Record<string, () => string> = {
  created: () => t("created", "作られた"),
  commented: () => t("commented", "コメントがついた"),
  reviewed: () => t("reviewed", "レビューされた"),
  changed: () => t("changed", "変わった"),
};
export const happened = (item: Item) =>
  [
    item.what && (happenings[item.what]?.() ?? item.what),
    item.cut && t("only its beginning came", "届いたのは冒頭だけ"),
  ]
    .filter(Boolean)
    .join(" · ");

const firstLine = (text: string) => text.trim().split("\n")[0] ?? "";

export function itemTitle(item: Item): string {
  if (item.thing !== null) return item.thing || item.entity;
  // What is no message and no change in a service is a note of the person's.
  if (!item.service) return item.entity;
  const words = firstLine(item.text) || t("(no text)", "（文はない）");
  const who = item.person ? t("You", "あなた") : item.who;
  return who ? t(`${who}: ${words}`, `${who}：${words}`) : words;
}

export const itemPlace = (item: Item) =>
  [
    item.account ?? item.source,
    item.direct ? t("direct message", "あなたとの会話") : item.place,
  ]
    .filter(Boolean)
    .join(" · ");

export function itemLine(item: Item): string {
  const what = [item.who, happened(item)].filter(Boolean).join(" ");
  const more =
    item.thing !== null ? what : item.service ? "" : firstLine(item.text);
  const check = item.unchecked === "failed" && t("not checked", "未確認");
  return [itemState(item)[1], itemPlace(item), more, check]
    .filter(Boolean)
    .join(" · ");
}

const unchecked: Record<string, () => string> = {
  failed: () =>
    t(
      "It could not be checked. That says nothing against it.",
      "確かめられませんでした。怪しいという意味ではありません。",
    ),
  // The settings tell that no model is set for it.
  unset: () => "",
  unknown: () =>
    t(
      "Nothing is recorded of whether it was checked.",
      "確かめたかどうかの記録がありません。",
    ),
};

/** What the check for words meant to mislead the secretary came to, where it
 * came to more than that there are none. */
export function checkWords({ planted, unchecked: why }: Item): string {
  if (planted === null || planted === undefined)
    return why ? (unchecked[why]?.() ?? why) : "";
  const doubt = t(
    "It may be written to mislead the secretary.",
    "秘書をだまそうとする文かもしれません。",
  );
  return [doubt, planted].filter(Boolean).join(" ");
}

const judges: Record<string, () => string> = {
  rule: () => t("A rule", "決まり"),
  model: () => t("The model", "AI"),
  prefilter: () => t("The model on this computer", "このパソコンの AI"),
  person: () => t("You", "あなた"),
};
export const judgeWords = (item: Item) =>
  item.by ? (judges[item.by]?.() ?? item.by) : t("Nobody yet", "まだ");

/** The remark is kept in the words the secretary reads. */
export const remarkWords = (said: string) =>
  ({
    "This was not worth it.": t("This was not worth it.", "要らなかった"),
    "The secretary should have been woken for this.": t(
      "You should have woken up for this.",
      "起こしてほしかった",
    ),
  })[said] ?? said;

// ---- Runs

export interface Runs extends Names {
  runs: Run[];
  more: boolean;
}

export interface Entry {
  n: number;
  at: string;
  kind:
    | "prompt"
    | "thought"
    | "message"
    | "plan"
    | "tool"
    | "result"
    | "permission"
    | "host"
    | "usage"
    | "end";
  body: Record<string, unknown>;
  html?: string | null;
}

export interface OneRun extends Names {
  run: Run;
  task: number | null;
  items: number[];
  entries: Entry[];
}

interface ShownEntry {
  icon: string;
  name: string;
  /** What is always there. */
  words: string;
  /** What is long, and opened when it is wanted. */
  more?: string;
  bad?: boolean;
}

const word = (value: unknown) => (typeof value === "string" ? value : "");

function planWords(body: Entry["body"]): string {
  const marks: Record<string, string> = { completed: "☑", in_progress: "▸" };
  const steps = Array.isArray(body.entries) ? body.entries : [];
  return steps
    .map((step) => `${marks[step.status] ?? "☐"} ${word(step.content)}`)
    .join("\n");
}

function toolWords(body: Entry["body"]): [string, string?] {
  const input = body.input as Record<string, unknown> | undefined;
  const command = word(input?.command);
  const title = word(body.title);
  if (command) return title && title !== command ? [title, command] : [command];
  const isEmpty = !input || Object.keys(input).length === 0;
  return isEmpty ? [title] : [title, JSON.stringify(input, null, 2)];
}

const answers: Record<string, () => string> = {
  allowed: () => t("Allowed", "許した"),
  refused: () => t("Refused", "断った"),
};

export function showEntry({ kind, body }: Entry): ShownEntry {
  const text = word(body.text).trim();
  switch (kind) {
    case "prompt":
      return {
        icon: "user",
        name: t("What it was given", "渡したもの"),
        words: firstLine(text),
        more: text,
      };
    case "thought":
      return { icon: "thought", name: t("Thought", "考え"), words: text };
    case "message":
      return { icon: "message", name: t("Said", "言葉"), words: text };
    case "plan":
      return {
        icon: "tasks",
        name: t("Plan", "計画"),
        words: planWords(body),
      };
    case "tool": {
      const [words, more] = toolWords(body);
      return { icon: "tool", name: t("Used a tool", "道具"), words, more };
    }
    case "result": {
      const bad = body.status === "failed";
      const output = word(body.output).trimEnd();
      const isShort = output.length <= 200 && !output.includes("\n");
      return {
        icon: bad ? "alert" : "ok",
        name: bad ? t("It failed", "失敗") : t("Result", "結果"),
        words: isShort ? output : firstLine(output).slice(0, 200),
        more: isShort ? undefined : output,
        bad,
      };
    }
    case "permission": {
      const allowed = body.allowed === true;
      const code = word(body.answer) || (allowed ? "allowed" : "refused");
      return {
        icon: "lock",
        name: t("Permission", "許可"),
        words: `${answers[code]?.() ?? code}: ${word(body.what)}`,
        bad: !allowed,
      };
    }
    case "host":
      return {
        icon: "block",
        name: t("Not let through", "通さなかった先"),
        words: word(body.host),
        bad: true,
      };
    case "usage": {
      const [amount, currency] = Array.isArray(body.cost) ? body.cost : [];
      const cost = amount === undefined ? "" : ` · ${amount} ${currency}`;
      return {
        icon: "clock",
        name: t("Used", "使用量"),
        words:
          t(
            `${body.used} of ${body.size} tokens`,
            `${body.used} / ${body.size} トークン`,
          ) + cost,
      };
    }
    case "end": {
      const error = word(body.error);
      const code = word(body.outcome);
      const [mark, words] = errandStates[code] ?? ["off", () => code];
      return {
        icon: "flag",
        name: t("End", "終わり"),
        words: error ? `${words()} (${error})` : words(),
        bad: mark === "bad",
      };
    }
    default:
      return { icon: "dots", name: kind, words: JSON.stringify(body) };
  }
}

// ---- What went out

export interface Call {
  call: string;
  service: string;
  account: string;
  tool: string;
  targets: string[];
  state: "waiting" | "done" | "stopped" | "failed" | "unknown";
  created: string;
  at: string;
  summary: string | null;
  text: string | null;
  task: number | null;
  ai: string | null;
  decided: Decided | null;
  /** What the text was before the person who agreed changed it. */
  before: string | null;
}

export interface Decided {
  by: string;
  rule?: string;
  why?: string;
  yes?: boolean;
  changed?: boolean;
}

export interface LedgerEntry {
  n: number;
  at: string;
  event: string;
  call: string | null;
  words: string;
}

const callStates: Record<Call["state"], Told> = {
  waiting: ["later", () => t("Waits", "まだ出していない")],
  done: ["ok", () => t("Done", "済み")],
  stopped: ["off", () => t("Stopped", "出さなかった")],
  failed: ["bad", () => t("Failed", "失敗した")],
  unknown: [
    "bad",
    () => t("Nobody knows whether it was done", "できたかわからない"),
  ],
};
export const callState = (call: Call): [Mark, string] => {
  const [mark, words] = callStates[call.state] ?? ["off", () => call.state];
  return [mark, words()];
};

/** What a tool does, in words. The name of one without any is shown as it is. */
const actions: Record<string, (to: string) => string> = {
  "slack message.post": (to) => t(`Post to ${to}`, `${to} に投稿する`),
  "slack message.update": (to) =>
    t(`Change a message in ${to}`, `${to} の投稿を書き直す`),
  "slack message.remove": (to) =>
    t(`Remove a message from ${to}`, `${to} の投稿を消す`),
  "slack messages.list": (to) => t(`Read ${to}`, `${to} を読む`),
};
export function callTitle(
  call: Pick<Call, "service" | "account" | "tool" | "targets">,
): string {
  const to = call.targets.join(t(", ", "、"));
  const words = actions[`${call.service} ${call.tool}`];
  if (to && words) return words(to);
  const name = t(
    `${call.tool} at ${call.account}`,
    `${call.account} で「${call.tool}」を行う`,
  );
  return to ? t(`${name}: ${to}`, `${name}：${to}`) : name;
}

/** Who decided on an action. */
export function decidedWords(decided: Decided | null): string {
  switch (decided?.by) {
    case undefined:
      return "";
    case "class":
      return t("Only you can see it", "あなたにしか見えない");
    case "rule":
      return t(
        `Your rule: ${decided.rule}`,
        `あなたの決めごと：${decided.rule}`,
      );
    case "claim":
      return t(
        "The service says that it only reads, and you trust it in that",
        "サービスが「読むだけ」と言い、あなたがそれを信じている",
      );
    case "model":
      return t(`The model: ${decided.why}`, `AI の判断：${decided.why}`);
    case "earlier_answer":
      return t(
        "You said no to the same before",
        "あなたが前に同じものを断った",
      );
    case "person":
      if (!decided.yes) return t("You said no", "あなたが断った");
      return decided.changed
        ? t("You agreed, with a text of your own", "あなたが文を直して進めた")
        : t("You agreed", "あなたが進めた");
    default:
      return decided?.by ?? "";
  }
}

const ledger: Record<string, () => string> = {
  called: () => t("Asked for", "頼まれた"),
  asked_anew: () => t("Asked for again", "もう一度頼まれた"),
  answered: () => t("Decided", "決まった"),
  state: () => t("Went on", "進んだ"),
  rewritten: () => t("Text changed", "文を直した"),
  read: () => t("Read", "読んだ"),
  reading: () => t("Reading", "読んでいる"),
  erased: () => t("Erased", "消した"),
  content_removed: () => t("Text removed", "文を消した"),
  started: () => t("Gate started", "Gate が始まった"),
  listening: () => t("Listening", "聞き始めた"),
  not_caught_up: () => t("Something was missed", "取りこぼしがある"),
  events_dropped: () => t("Arrivals dropped", "届いたものを捨てた"),
  event_rewritten: () => t("Arrival changed", "届いたものを直した"),
  event_stopped: () => t("Arrival stopped", "届いたものを止めた"),
  run_opened: () => t("Run began", "実行が始まった"),
  run_closed: () => t("Run ended", "実行が終わった"),
  keys_replaced: () => t("Keys replaced", "鍵を替えた"),
  setup_begun: () => t("Connecting", "つなぎ始めた"),
  setup_ended: () => t("Not connected", "つながなかった"),
  account_connected: () => t("Account connected", "アカウントをつないだ"),
  account_removed: () => t("Account removed", "アカウントを外した"),
  account_described: () => t("Account described", "アカウントの説明を変えた"),
  ai_let_in: () => t("AI let in", "AI を通した"),
  ai_changed: () => t("AI changed", "AI の範囲を変えた"),
  ai_ended: () => t("AI ended", "AI を終わらせた"),
  ai_refused: () => t("AI refused", "AI を断った"),
};
export const ledgerWords = (entry: LedgerEntry) =>
  ledger[entry.event]?.() ?? entry.event.replaceAll("_", " ");
