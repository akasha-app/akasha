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
  /** What is linked to and is not there, or is more than one. A name has its
   * brackets, and a path stands alone. */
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

const plainName = (name: string) =>
  name
    .normalize("NFKC")
    .trim()
    .replace(/^\/+/, "")
    .toLowerCase()
    .replace(/\.md$/, "");

/** What a text leads to, and the words that lead there. */
export interface Lead {
  /** As it stands in the text. */
  said: string;
  words: string;
  /** The document, where there is exactly one. */
  to?: string;
  /** What it is called, where the words say something else. */
  title?: string;
}

const withoutCode = (text: string) =>
  text
    .replace(
      /^( {0,3})(`{3,}|~{3,})[^\n]*\n[\s\S]*?(?:^ {0,3}\2[`~]* *$|$(?![\s\S]))/gm,
      "",
    )
    .replace(/(`+)(?!`)[^\n]*?[^`\n]\1(?!`)/g, "");

// As Archive makes them: of its own, or after a path where the file has none.
// What a person wrote into a file as its name there can be anything else.
const REFERENCE = "(?:[\\w-]{1,64}\\/)?(?:[0-9a-f]{32}|p[0-9a-f]{24})";
const isWhole = new RegExp(`^${REFERENCE}$`);
/** Whether it has the shape of a reference, and nothing else in it. */
export const isReference = (of: string) =>
  isWhole.test(of) && !of.endsWith("\n");

/** What in a text may lead to a document, as it also stands in what is drawn
 * of the text: the name within its marks, or the reference. */
export const MARKS = new RegExp(
  String.raw`\[\[([^\]\n]+)\]\]|\barchive:(${REFERENCE})(?![\w/-])`,
  "g",
);
/** A link to a file, as the server drew it. */
const FILED = /\bdata-md-link="([^"]*)"/g;

/** Where a path leads from the folder of a file, or nothing beyond Archive. */
function resolved(from: string, path: string): string | undefined {
  const parts = from.split("/").slice(0, -1);
  for (const part of path.split("/")) {
    if (part === "..") {
      if (!parts.length) return undefined;
      parts.pop();
    } else if (part && part !== ".") parts.push(part);
  }
  return parts.join("/");
}

const decoded = (path: string) => {
  try {
    return decodeURIComponent(path);
  } catch {
    return path;
  }
};

const lead = (said: string, words: string, one: Placed | undefined): Lead => ({
  said,
  words,
  ...(one && { to: one.reference }),
  ...(one && plainName(words) !== plainName(one.title) && { title: one.title }),
});

/** What there is exactly one of by its name. */
function alone(links: Placed[], name: (path: string) => string) {
  const found = new Map<string, Placed | undefined>();
  for (const one of links) {
    const key = name(plainName(one.path));
    found.set(key, found.has(key) ? undefined : one);
  }
  return found;
}

/** Archive tells which documents a text links to, and not by which words. The
 * words are matched with those alone, so nothing else can be led to. */
export function leadsOf(
  of: Pick<OneDocument, "text" | "html" | "links" | "unresolved" | "path">,
): Lead[] {
  const found = new Map<string, Lead>();
  const byPath = alone(of.links, (path) => path);
  const byName = alone(of.links, (path) => path.split("/").at(-1) ?? "");
  const byReference = new Map(of.links.map((one) => [one.reference, one]));
  const unsettled = new Set(of.unresolved);
  // In a table the mark before a label is escaped, and is drawn without that.
  const text = withoutCode(of.text).replaceAll("\\|", "|");
  for (const { 0: said, 1: inside, 2: reference, index } of text.matchAll(
    MARKS,
  )) {
    if (reference) {
      const one = byReference.get(reference);
      found.set(said, lead(said, one?.title ?? said, one));
      continue;
    }
    const [target = "", label] = (inside ?? "").split("|");
    const named = (target.split("#")[0] ?? "").trim();
    const name = plainName(named);
    const isEmbedded = text[index - 1] === "!";
    if (!name || (isEmbedded && /\.(?!md$)\w+$/.test(name))) continue;
    const one = unsettled.has(`[[${named}]]`)
      ? undefined
      : (named.includes("/") ? byPath : byName).get(name);
    found.set(said, lead(said, (label ?? target).trim(), one));
  }
  for (const [, drawn = ""] of (of.html ?? "").matchAll(FILED)) {
    const path = decode(drawn);
    const to = resolved(of.path, decoded(path.split("#")[0] ?? ""));
    found.set(path, lead(path, "", to ? byPath.get(plainName(to)) : undefined));
  }
  return [...found.values()];
}

/** The document a frame asks for, if its text leads there. Only what this page
 * found itself is ever made an address. */
export function toDocument(
  asked: string,
  leads: Lead[] | undefined,
): string | undefined {
  if (!asked.startsWith("archive:")) return undefined;
  const reference = asked.slice("archive:".length);
  return isReference(reference)
    ? leads?.find(({ to }) => to === reference)?.to
    : undefined;
}

export interface Heading {
  level: number;
  words: string;
  /** Which of the headings of the text it is. */
  at: number;
}

/** With fewer than these, all of a text is soon found without a list. */
const FEWEST = 3;

/** The headings that are worth a list: those of the two highest levels. */
export function listed(all: Heading[]): Heading[] {
  const named = all.filter(({ words }) => words);
  const highest = Math.min(...named.map(({ level }) => level));
  const told = named.filter(({ level }) => level <= highest + 1);
  return told.length < FEWEST ? [] : told;
}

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
