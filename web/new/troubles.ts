import { type Desk, lostWords } from "../src/desk.ts";
import { t } from "../src/language.ts";
import { isBelow, type Now, problemWords } from "../src/now.ts";

/** One that is mended in the rules leads there. */
type Trouble = [what: string, more: string, to?: "/rules"];

/** That the rules cannot be understood, so that nothing may pass by them. */
export const stopWords = (stops: string): Trouble => [
  t("Nothing goes out", "何も送れません"),
  t(
    `Until the rules are mended: ${stops}`,
    `決めごとのファイルを直すまで止まります：${stops}`,
  ),
];

/** What does not work as it should, each told once. What stands above every
 * page is left to that. */
export function troubles(
  now?: Pick<Now, "problems">,
  desk?: Pick<Desk, "gate" | "stops" | "lost">,
): Trouble[] {
  const gate = desk?.gate;
  const others = (now?.problems ?? []).filter(
    ({ what }) => what !== "gate" || !gate,
  );
  return [
    ...[...(gate ? [gate] : []), ...others].filter(isBelow).map(problemWords),
    ...[
      ...(desk?.stops ? [stopWords(desk.stops)] : []),
      ...(desk?.lost ?? []).map(lostWords),
    ].map(([what, more]): Trouble => [what, more, "/rules"]),
  ];
}
