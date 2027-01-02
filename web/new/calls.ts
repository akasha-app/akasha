import type { Action } from "../src/desk.ts";
import { t } from "../src/language.ts";
import type { Call } from "../src/records.ts";

/** What a tool does, in words. The name of one without any is shown as it is. */
const actions: Record<string, (to: string) => string> = {
  "slack message.post": (to) => t(`Post to ${to}`, `${to} に投稿する`),
  "slack message.update": (to) =>
    t(`Change a message in ${to}`, `${to} の投稿を書き直す`),
  "slack message.remove": (to) =>
    t(`Remove a message from ${to}`, `${to} の投稿を消す`),
  "slack messages.list": (to) => t(`Read ${to}`, `${to} を読む`),
  "gmail mail.send": (to) => t(`Write to ${to}`, `${to} にメールを送る`),
  "github comment.post": (to) =>
    t(`Comment on ${to}`, `${to} にコメントを書く`),
  "google_calendar event.create": (to) =>
    t(`Put an event into ${to}`, `${to} に予定を入れる`),
};

/** The same once it was done. */
const pasts: Record<string, (to: string) => string> = {
  "slack message.post": (to) => t(`Posted to ${to}`, `${to} に投稿した`),
  "slack message.update": (to) =>
    t(`Changed a message in ${to}`, `${to} の投稿を書き直した`),
  "slack message.remove": (to) =>
    t(`Removed a message from ${to}`, `${to} の投稿を消した`),
  "slack messages.list": (to) => t(`Read ${to}`, `${to} を読んだ`),
  "gmail mail.send": (to) => t(`Wrote to ${to}`, `${to} にメールを送った`),
  "github comment.post": (to) =>
    t(`Commented on ${to}`, `${to} にコメントを書いた`),
  "google_calendar event.create": (to) =>
    t(`Put an event into ${to}`, `${to} に予定を入れた`),
};
/** What came of an action, as a sentence of a report. */
export function callSentence(call: Call): string {
  const to = call.targets.join(t(", ", "、"));
  const name = `${call.service} ${call.tool}`;
  const plain = t(
    `${call.tool} at ${call.account}${to && ` for ${to}`}`,
    `${call.account} で「${call.tool}」を${to && ` ${to} に`}`,
  );
  const title = (to && actions[name]?.(to)) || plain + t("", "行う");
  const told: Record<Call["state"], () => string> = {
    done: () =>
      ((to && pasts[name]?.(to)) || plain + t(" was done", "行った")) +
      t(".", "。"),
    stopped: () =>
      t(
        `${title}: it did not go out.`,
        `${title}ところだったが、出さなかった。`,
      ),
    failed: () => t(`${title}: it failed.`, `${title}ところで失敗した。`),
    unknown: () =>
      t(
        `${title}: nobody knows whether it was done.`,
        `${title}ところまで進めたが、できたかわからない。`,
      ),
    waiting: () => t(`${title}: it waits.`, `${title}のを待っている。`),
  };
  return told[call.state]?.() ?? title;
}

/** What one presses to have it done. */
const verbs: Record<string, () => string> = {
  "slack message.post": () => t("Post it", "投稿する"),
  "slack message.update": () => t("Change it", "書き直す"),
  "slack message.remove": () => t("Remove it", "消す"),
  "github comment.post": () => t("Comment", "コメントを書く"),
  "gmail mail.send": () => t("Send it", "送る"),
  "google_calendar event.create": () => t("Put it in", "予定を入れる"),
};
export const verbOf = ({ service, action }: Action) =>
  verbs[`${service} ${action}`]?.() ?? t("Go ahead", "進める");

/** What only adds something, or is turned by its opposite. That it cannot be
 * taken back is true of almost all that goes out. What is not named here, as
 * nobody thought of it yet, is heavy. */
const ordinary = new Set([
  "slack message.post",
  "github comment.post",
  "github issue.create",
  "github issue.close",
  "github issue.reopen",
  "github labels.add",
  "github assignees.add",
]);
/** Whether something may be lost for good with it. */
export const isHeavy = (action: Action) =>
  action.can_be_undone !== true &&
  (action.can_be_undone !== false ||
    action.class === "final" ||
    !ordinary.has(`${action.service} ${action.action}`));
