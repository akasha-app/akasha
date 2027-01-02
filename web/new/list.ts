import { createSignal } from "solid-js";

/** How many a list begins with, and how many more are shown each time. */
const STEP = 50;
/** How far back something is looked for in a list that grows without an end. */
export const BACK = 200;

/** How far back a list goes. It begins anew for each part of it. */
export function createLimit(part: () => unknown) {
  const [more, setMore] = createSignal({ of: part(), limit: STEP });
  const limit = () => (more().of === part() ? more().limit : STEP);
  const raise = () => setMore({ of: part(), limit: limit() + STEP });
  return { limit, raise };
}
