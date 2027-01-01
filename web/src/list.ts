import { createMemo, createSignal } from "solid-js";
import { one } from "./route.ts";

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

interface First {
  of: unknown;
  id?: string;
}

/** What is open: what the address names, or what came first when the list was
 * opened. `ids` tells nothing while it still shows another part. It does not change under the person when something new arrives. */
export function createOpen(
  part: () => unknown,
  ids: () => (string | number)[] | undefined,
) {
  const first = createMemo((had?: First): First => {
    const of = part();
    if (had && had.of === of && had.id !== undefined) return had;
    const id = ids()?.[0];
    return { of, id: id === undefined ? undefined : String(id) };
  });
  return () => one() ?? first().id;
}
