import { t } from "../src/language.ts";
import { beside, dayName } from "./days.ts";
import { decode } from "./hidden.ts";

/** What names a document wherever it is told of. */
export interface Named {
  reference: string;
  title: string;
}
export interface Placed extends Named {
  /** Where its file is below the folder of Archive. */
  path: string;
}

export interface Passage {
  /** The headings it stands below. */
  heading: string[];
  excerpt: string;
}

export interface Listed extends Placed {
  date: string | null;
  kind: string | null;
  topics: string[];
  tags: string[];
  passages: Passage[];
  /** What Archive found it by, where it was asked for words. */
  match: "words" | "some_words" | "meaning" | null;
}

export interface Documents {
  /** The words that were looked for. */
  q: string;
  documents: Listed[];
  more: boolean;
  /** There are others, and the list is as long as it can be. */
  cut: boolean;
  /** What a list can be narrowed to. */
  topics: string[];
  tags: string[];
  kinds: string[];
  /** Whether it was looked for by meaning as well. */
  semantic: "available" | "partial" | "unavailable" | null;
}

export interface OneDocument extends Listed {
  /** When its file was last written. */
  changed: string | null;
  text: string;
  html: string | null;
  /** The text that its last revision replaced, if Archive has one. */
  before: string | null;
  /** What stands before the text in its file, for programs. */
  front: string | null;
  date_from: string | null;
  links: Placed[];
  /** What is linked to and is not there. */
  unresolved: string[];
  backlinks: Placed[];
  confirmed: Placed[];
  suggested: Placed[];
  shared: (Placed & { by: string[] })[];
  similar: (Placed & { passage: Passage | null })[];
}

/** Archive is not installed. */
export interface NoArchive {
  none: true;
}
export interface Gone {
  gone: string;
}

/** A reference to a document of another record holds a slash. */
export const addressOf = (reference: string) =>
  `/archive/${encodeURIComponent(reference)}`;

const wordsIn = (html: string) => decode(html.replace(/<[^>]*>/g, "")).trim();

/** The page names the document above its text, and the text mostly does, too. */
export function withoutTitle(html: string, title: string): string {
  const [all, inside] = /^\s*<h1\b[^>]*>([\s\S]*?)<\/h1>\s*/i.exec(html) ?? [];
  return all && wordsIn(inside ?? "") === title.trim()
    ? html.slice(all.length)
    : html;
}

/** Archive gives an excerpt as it stands in the file. A list shows it in one
 * line, where the marks would only be in the way. */
export const excerptWords = (excerpt: string) =>
  excerpt
    .replace(/^\s*(?:>\s*)*(?:[-*+]\s+|\d+[.)]\s+)?(?:\[[ xX]\]\s+)?/, "")
    .replace(/\[\[(?:[^\]|]*\|)?([^\]]*)\]\]/g, "$1")
    .replace(/!?\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/\*\*(\S(?:.*?\S)?)\*\*/g, "$1")
    .replace(/`([^`]+)`/g, "$1")
    .trim();

/** A day has no hour, so it must not be read as one of another place. */
const dayIn = (date: string) => {
  const [year, month, day] = date.split("-").map(Number);
  return new Date(year ?? 0, (month ?? 1) - 1, day ?? 1);
};

const told = (
  date: string,
  how: Intl.DateTimeFormatOptions,
  language?: string,
) => new Intl.DateTimeFormat(t("en", "ja", language), how).format(dayIn(date));

export const dateWords = (date: string) =>
  told(date, { year: "numeric", month: "long", day: "numeric" });
/** Names the year only where it is another than that of `now`, if that is
 * given. */
export const shortDate = (date: string, now?: Date) =>
  now && !date.startsWith(`${now.getFullYear()}-`)
    ? date.replaceAll("-", "/")
    : told(date, { month: "short", day: "numeric" });

export function byMonth<T extends { date: string | null }>(
  all: T[],
  language?: string,
): { name: string; of: T[] }[] {
  const months = new Map<string, T[]>();
  const undated = t("Without a date", "日付なし", language);
  for (const one of all) {
    const name = one.date
      ? told(one.date, { year: "numeric", month: "long" }, language)
      : undated;
    months.set(name, [...(months.get(name) ?? []), one]);
  }
  const groups = [...months].map(([name, of]) => ({ name, of }));
  return [
    ...groups.filter(({ name }) => name !== undated),
    ...groups.filter(({ name }) => name === undated),
  ];
}

/** The first day of the last so many. */
export const sinceOf = (days: string | undefined, now: Date) =>
  /^\d{1,4}$/.test(days ?? "")
    ? dayName(beside(now, -Number(days)))
    : undefined;
