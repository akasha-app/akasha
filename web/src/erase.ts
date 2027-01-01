import { t } from "./language.ts";

/** What an erasing answers with, once for finding and once for removing. */
export interface Found {
  items: { id: string; under_way?: boolean }[];
  /** What says it and is not changed from here. */
  still_in?: string[];
  /** The components nobody could ask, with why. */
  unreached?: Record<string, string>;
}
export interface Erased extends Omit<Found, "items"> {
  erased: string[];
  unknown: string[];
  under_way?: string[];
}

const kinds: [starts: string, name: () => string, page?: string][] = [
  ["inbox:", () => t("Arrived", "届いたもの"), "inbox"],
  ["task:", () => t("Tasks", "仕事"), "tasks"],
  ["errand:", () => t("Errands of the crew", "作業係の作業")],
  ["run:", () => t("Runs", "実行の記録"), "journal"],
  ["action:", () => t("What was to go out", "送る前に確認したもの")],
  ["said:", () => t("Conversations", "会話の記録")],
  ["granted:", () => t("Rules for one task", "仕事の間だけの決めごと")],
  ["file:", () => t("Files of the agent", "秘書が残したファイル")],
  ["cortex:", () => t("Cortex, its memory", "Cortex（記憶）")],
  ["archive:", () => t("Archive, its documents", "Archive（文書）")],
  ["gate:call:", () => t("What was sent", "送ったもの"), "sent"],
  ["gate:", () => t("The record of Gate", "Gate の記録")],
];

/** One thing of it, by what it is and how it is called there. */
export function part(id: string) {
  const [starts, name, page] = kinds.find(([starts]) =>
    id.startsWith(starts),
  ) ?? ["", () => t("Other", "ほか")];
  const own = id.slice(starts.length);
  return { kind: name(), name: own, page };
}

/** The same things set apart by what they are, in the order they came. */
export function groupIds(ids: string[]): { kind: string; ids: string[] }[] {
  const kinds = new Map<string, string[]>();
  for (const id of ids) {
    const { kind } = part(id);
    kinds.set(kind, [...(kinds.get(kind) ?? []), id]);
  }
  return [...kinds].map(([kind, ids]) => ({ kind, ids }));
}
