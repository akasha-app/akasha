/** The names of things in what the server tells, by which they stay the same
 * from one answer to the next. What only points at a run or an errand, such as
 * a task at its last run, is not named by it: that changes. */
export function name(one: Record<string, unknown>) {
  if (one.started !== undefined) return one.run as number;
  const own = one.id ?? one.n ?? one.call ?? one.errand ?? one.reference;
  return typeof own === "number" || typeof own === "string" ? own : undefined;
}
