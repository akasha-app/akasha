/** When the secretary writes, as "08:30". None of a kind is a choice too. */
export interface Times {
  report: string[];
  daily: string[];
}

/** As the server keeps them. */
export interface KeptTimes extends Times {
  /** Which of them the person saw when they changed them. */
  version: string;
  /** Not everywhere may the file with the settings be written. */
  writable: boolean;
}

export const tidy = (times: string[]) =>
  [...new Set(times.filter(Boolean))].toSorted();

export const isSame = (one: Times, other: Times) =>
  (["report", "daily"] as const).every(
    (kind) => tidy(one[kind]).join() === tidy(other[kind]).join(),
  );

const HOURS = 24;

/** What a time that is added begins with: an hour after the last. */
export function another(times: string[]): string {
  const [hour = 7, minute = 0] = (tidy(times).at(-1) ?? "")
    .split(":")
    .flatMap((part) => (part ? [Number(part)] : []));
  const after = Array.from({ length: HOURS }, (_, by) =>
    [(hour + 1 + by) % HOURS, minute]
      .map((part) => String(part).padStart(2, "0"))
      .join(":"),
  );
  return after.find((one) => !times.includes(one)) ?? "00:00";
}
