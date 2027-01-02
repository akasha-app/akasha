import { t } from "../src/language.ts";
import {
  type Call,
  callState,
  type Decided,
  decidedWords,
  type LedgerEntry,
} from "../src/records.ts";

// What became of an action, in the words for what it does.

export interface Step {
  at: string | null;
  words: string;
  /** What the text was before this. */
  before?: string;
}

const came: Record<string, () => string> = {
  "slack message.post": () => t("Posted", "投稿した"),
  "slack message.update": () => t("Changed", "書き直した"),
  "slack message.remove": () => t("Removed", "消した"),
  "slack messages.list": () => t("Read", "読んだ"),
  "gmail mail.send": () => t("Sent", "送れた"),
  "github issue_comment.create": () => t("Commented", "コメントを書いた"),
  "google_calendar event.create": () => t("Put in", "予定を入れた"),
};
/** What came of an action, in the words for what it does. */
export const callResult = (call: Call): string =>
  (call.state === "done" && came[`${call.service} ${call.tool}`]?.()) ||
  callState(call)[1];

/** Who let it go or held it back, without the rule as it is written. */
function decisionWords(call: Call, decided: Decided): string {
  if (decided.by === "person" || decided.by === "earlier_answer")
    return decidedWords(decided);
  const why =
    decided.by === "rule"
      ? t("your rule", "あなたの決めごと")
      : decidedWords(decided);
  return call.state === "stopped"
    ? t(`Held back (${why})`, `止めた（${why}）`)
    : t(`Went without a question (${why})`, `聞かずに進めた（${why}）`);
}

/** What became of an action, each thing said once. What the ledger adds is
 * when it was decided. */
export function callSteps(call: Call, entries: LedgerEntry[]): Step[] {
  const { decided } = call;
  const steps: Step[] = [
    { at: call.created, words: t("Asked for", "頼まれた") },
  ];
  if (decided)
    steps.push({
      at: entries.find(({ event }) => event === "answered")?.at ?? null,
      words: decisionWords(call, decided),
      before: (decided.changed && call.before) || undefined,
    });
  if (call.state !== "stopped" || !decided)
    steps.push({ at: call.at, words: callResult(call) });
  return steps;
}
