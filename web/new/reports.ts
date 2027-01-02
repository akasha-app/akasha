import type { Passage, Step } from "../src/desk.ts";
import { t } from "../src/language.ts";
import { type Names, type Run, wentWell } from "../src/now.ts";
import type { Call, Item } from "../src/records.ts";
import { onDay } from "./story.ts";

// What the secretary writes for the person at its set times.

export interface Brief {
  id: number;
  /** A report tells of what came since the one before it, and asks. A daily
   * tells of the day up to then, and asks nothing. */
  kind: "report" | "daily";
  /** When it was to be written. The day it is of is the day of this. */
  planned: string;
  /** It tells of what came after this, until `at`. */
  since: string;
  at: string;
  /** What it asks, and what it asks again since it was not answered. */
  waits: string[];
  carried: string[];
  /** What the secretary says to it. Nothing until it wrote, and where it could
   * not, for the reason in `unwritten`. */
  by: "secretary" | "records";
  passages: Passage[];
  unwritten: string | null;
  plan: { done: Step[]; tomorrow: Step[]; ahead: Step[] } | null;
  read: boolean;
}

/** One thing that cannot wait for a report. */
export interface Pressing {
  wait: string;
  /** Why it cannot, in the words of the secretary. */
  why: string | null;
  due: string | null;
  /** When the person is told once more if they put it off now. */
  remind: string | null;
  /** They had put it off, and this is that once more. */
  again: boolean;
}

export interface Briefs extends Names {
  /** The latest first. */
  briefs: Brief[];
  /** What is still to be written, the soonest first. */
  next: Pick<Brief, "planned" | "kind">[];
  urgent: { waits: Pressing[] };
  /** The days on which the secretary wrote in its diary. */
  diary: string[];
  /** What the person set aside. */
  later: { wait: string }[];
}

/** What was recorded in a stretch of time, with what was written of it. */
export interface Stretch extends Names {
  /** Of a day, its name. */
  date?: string;
  /** Of the latest report, how much the next one has to tell of so far. */
  after?: { done: number; arrived: number } | null;
  briefs: Brief[];
  done: { task: number; at: string }[];
  arrived: Item[];
  sent: Call[];
  runs: Run[];
}

export const hourWords = (planned: string): string => {
  const hour = new Date(planned).getHours();
  if (hour < 4 || hour >= 20) return t("night", "夜");
  if (hour < 11) return t("morning", "朝");
  return hour < 16 ? t("noon", "昼") : t("evening", "夕方");
};

export const isReport = ({ kind }: Pick<Brief, "kind">) => kind === "report";

export const briefName = (brief: Pick<Brief, "planned" | "kind">): string => {
  const hour = hourWords(brief.planned);
  return isReport(brief)
    ? t(`Report of the ${hour}`, `${hour}の報告`)
    : t("Day report", "日報");
};

/** Where a report or a day report is read. */
export const briefPlace = (brief: Brief) => `/report/${brief.id}`;

/** The latest daily of a day, which tells of the most of it. */
export const dailyOf = (briefs: Brief[], day: Date) =>
  briefs
    .filter((one) => !isReport(one) && onDay(one.planned, day))
    .reduce<Brief | undefined>(
      (last, one) =>
        last && Date.parse(last.at) >= Date.parse(one.at) ? last : one,
      undefined,
    );

/** All that the secretary says to a report, as one text. */
export const wordsOf = ({ passages }: Pick<Brief, "passages">) => ({
  text: passages.map(({ text }) => text).join("\n\n"),
  html: passages.every(({ html }) => html)
    ? passages.map(({ html }) => html).join("\n")
    : null,
});

/** The records all of it rests on, each once. */
export const sourcesOf = ({ passages }: Pick<Brief, "passages">) => {
  const all = passages.flatMap(({ from }) => from);
  const names = all.map(({ kind, id }) => `${kind}:${id}`);
  return all.filter((_, at) => names.indexOf(names[at] ?? "") === at);
};

const unwritten: Record<string, () => string> = {
  to_come: () =>
    t(
      "The secretary is still to write. Its words appear here by themselves.",
      "秘書の言葉は、これから届きます。書けたら、ここに出ます。",
    ),
  usage_share: () =>
    t(
      "The secretary could not write, as it had spent the share of the usage limits that you set.",
      "秘書の言葉はありません。利用枠のうち、決めた分を使いきっていました。",
    ),
  daily_limit: () =>
    t(
      "The secretary could not write, as it had run as often as you allow in a day.",
      "秘書の言葉はありません。1日に動ける回数を使いきっていました。",
    ),
  signed_out: () =>
    t(
      "The secretary could not write, as the login of its AI had ended.",
      "秘書の言葉はありません。AI のログインが切れていました。",
    ),
  unable: () =>
    t(
      "The secretary could not write, as it was not able to work.",
      "秘書の言葉はありません。秘書が動けませんでした。",
    ),
  too_late: () =>
    t(
      "The secretary did not write in time.",
      "秘書の言葉はありません。時間内に書き上がりませんでした。",
    ),
  not_by_the_records: () =>
    t(
      "What the secretary wrote did not hold by the records, so it is left out.",
      "秘書の言葉はありません。書いた文が記録と合わなかったので、載せていません。",
    ),
  read_already: () =>
    t(
      "The secretary wrote nothing, as you had read it before.",
      "秘書の言葉はありません。書く前に、あなたが読み終えていました。",
    ),
};
/** Why there are no words of the secretary. */
export function whyNoWords(brief: Brief): string | undefined {
  if (brief.passages.length) return;
  const words = brief.unwritten && unwritten[brief.unwritten]?.();
  if (words) return words;
  return brief.unwritten
    ? t(
        `The secretary could not write (${brief.unwritten}).`,
        `秘書の言葉はありません。書けませんでした（${brief.unwritten}）。`,
      )
    : t(
        "The secretary had nothing to add to the records.",
        "秘書の言葉はありません。記録だけをまとめました。",
      );
}

/** The earliest first, however the server told them. */
export const inOrder = (briefs: Brief[]) =>
  briefs.toSorted((a, b) => Date.parse(a.at) - Date.parse(b.at) || a.id - b.id);

/** Reports lead to reports, and day reports to day reports. */
export function neighbours(all: Brief[], of: Brief) {
  const alike = inOrder(all.filter(({ kind }) => kind === of.kind));
  const at = alike.findIndex(({ id }) => id === of.id);
  return at < 0 ? {} : { before: alike[at - 1], after: alike[at + 1] };
}

/** The runs of a stretch of time that failed by its end. One that was under way
 * then is for the report after it to tell of. Where the stretch begins is up to
 * the server, as the first report also tells of the moment it begins with. */
export const failedIn = (runs: Run[], until: Date) =>
  runs.filter((run) => {
    const ended = Date.parse(run.ended ?? "");
    return !wentWell(run) && ended <= +until;
  });

/** The last one written of a kind, however the server told them. */
export const latestOf = (briefs: Brief[], kind: Brief["kind"]) =>
  inOrder(briefs.filter((one) => one.kind === kind)).at(-1);

/** What waits, together with what waits as long for the same reason. */
export const byReason = <T extends { why: string | null; until?: string }>(
  waiting: T[],
): T[][] => [
  ...Map.groupBy(waiting, ({ why, until }) =>
    JSON.stringify([why, until]),
  ).values(),
];
