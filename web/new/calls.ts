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
  "github issue_comment.create": (to) =>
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
  "github issue_comment.create": (to) =>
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
