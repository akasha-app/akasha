import type { Passage } from "../src/desk.ts";

/** What was written of a day. Without passages nothing was, which is no fault
 * of anything. */
export interface Entry {
  passages: Passage[];
  /** How it felt, in a few words of its own. */
  mood: string | null;
}

/** The days beside one, of those on which something was written. */
export const daysBeside = (days: string[], day: string) => {
  const sorted = days.toSorted();
  return {
    before: sorted.findLast((one) => one < day),
    after: sorted.find((one) => one > day),
  };
};
