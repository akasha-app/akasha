import { t } from "../src/language.ts";
import type { Now } from "../src/now.ts";

/** What is at work, and apart from it what stands still until the person
 * answers. Nothing where nothing runs. */
export const atWork = (running: number, held: number): string =>
  [
    running > held &&
      t(`${running - held} at work`, `動作中 ${running - held}`),
    held > 0 && t(`${held} held`, `返事待ち ${held}`),
  ]
    .filter(Boolean)
    .join(t(", ", "・"));

/** How it goes, in one sentence. */
export function summary(now: Now, held: number): string {
  if (!now.serving)
    return t(
      "Akasha does not run, so nothing starts.",
      "Akasha が動いていないので、何も始まりません。",
    );
  if (now.running.length) return atWork(now.running.length, held);
  if (now.waiting.length)
    return t(
      "Nothing runs. What waits tells why below.",
      "動いているものはありません。待っている理由は下にあります。",
    );
  return t(
    "Nothing runs and nothing waits to start.",
    "動いているものも、始まるのを待っているものもありません。",
  );
}
