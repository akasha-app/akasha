import { t } from "../src/language.ts";

const pad = (n: number) => String(n).padStart(2, "0");

/** A day as an address names it. */
export const dayName = (day: Date) =>
  `${day.getFullYear()}-${pad(day.getMonth() + 1)}-${pad(day.getDate())}`;

/** The end of the day an address names, so that all of the day is before it. */
export function dayOf(name = ""): Date | undefined {
  const [, year, month, date] = /^(\d{4})-(\d\d)-(\d\d)$/.exec(name) ?? [];
  if (!year) return undefined;
  const day = new Date(
    Number(year),
    Number(month) - 1,
    Number(date),
    23,
    59,
    59,
    999,
  );
  return dayName(day) === name ? day : undefined;
}

export const beside = (day: Date, by: number) => {
  const other = new Date(day);
  other.setDate(day.getDate() + by);
  return other;
};

export const dayWords = (day: Date) =>
  new Intl.DateTimeFormat(t("en", "ja"), {
    month: "long",
    day: "numeric",
  }).format(day);

export const weekday = (day: Date) =>
  new Intl.DateTimeFormat(t("en", "ja"), { weekday: "long" }).format(day);
