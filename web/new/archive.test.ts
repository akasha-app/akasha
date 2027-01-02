import { expect, test } from "bun:test";
import {
  addressOf,
  byMonth,
  excerptWords,
  isReference,
  leadsOf,
  listed,
  sinceOf,
  toDocument,
  withoutTitle,
} from "./archive.ts";

test("a reference of another record stays one part of an address", () => {
  expect(addressOf("home/0a1b")).toBe("/archive/home%2F0a1b");
});

test("the title stands once, and a first heading that says more stays", () => {
  expect(withoutTitle("<h1>The kiln</h1>\n<p>x</p>", "The kiln")).toBe(
    "<p>x</p>",
  );
  const other = "<h1>The old kiln</h1><p>x</p>";
  expect(withoutTitle(other, "The kiln")).toBe(other);
  const later = "<p>x</p><h1>The kiln</h1>";
  expect(withoutTitle(later, "The kiln")).toBe(later);
});

test("documents stand by the month, and those without a day come last", () => {
  const day = (id: string, date: string | null) => ({ id, date });
  const groups = byMonth(
    [
      day("a", "2026-12-28"),
      day("b", null),
      day("c", "2026-12-02"),
      day("d", "2025-12-30"),
    ],
    "ja",
  );
  expect(groups.map(({ name, of }) => [name, of.map(({ id }) => id)])).toEqual([
    ["2026年12月", ["a", "c"]],
    ["2025年12月", ["d"]],
    ["日付なし", ["b"]],
  ]);
});

test("a stretch of time begins so many days before today", () => {
  const now = new Date(2027, 0, 2, 9);
  expect(sinceOf("30", now)).toBe("2026-12-03");
  expect(sinceOf("", now)).toBeUndefined();
  expect(sinceOf("nonsense", now)).toBeUndefined();
});

test("an excerpt is read without the marks of Markdown", () => {
  expect(excerptWords("- [x] Mugs **30**, see [[Notes|the notes]]")).toBe(
    "Mugs 30, see the notes",
  );
  expect(excerptWords("> Ask [the fair](https://fair.example) `now`")).toBe(
    "Ask the fair now",
  );
  // A name of a file or a product of two numbers is no mark.
  expect(excerptWords("snake_case_name and 2 * 3 * 4")).toBe(
    "snake_case_name and 2 * 3 * 4",
  );
});

const ONE = "0a".repeat(16);
const TWO = "1b".repeat(16);
const THREE = `home/${"2c".repeat(16)}`;
const FOUR = `p${"3d".repeat(12)}`;
const to = (reference: string, title: string, path: string) => ({
  reference,
  title,
  path,
});
const links = [
  to(ONE, "The kiln", "Workshop/Kiln notes.md"),
  to(TWO, "2026", "Workshop/Glazes/2026.md"),
  to(THREE, "Rent", "Rent.md"),
  to(FOUR, "Plans", "Workshop/Plans.md"),
];
const leadsIn = (
  text: string,
  of: Partial<Parameters<typeof leadsOf>[0]> = {},
) =>
  leadsOf({
    text,
    html: null,
    links,
    unresolved: [],
    path: "Workshop/Here.md",
    ...of,
  });
const leadTo = (text: string) => leadsIn(text).map((one) => one.to);
/** As the server draws a link to a file. */
const filed = (...paths: string[]) => ({
  html: paths
    .map((to) => `<span class="md-link" data-md-link="${to}">x</span>`)
    .join(" "),
});

test("a name between brackets leads to the document of that file", () => {
  expect(leadsIn("See [[2026]] and [[Rent|the room]].")).toEqual([
    { said: "[[2026]]", words: "2026", to: TWO },
    { said: "[[Rent|the room]]", words: "the room", to: THREE, title: "Rent" },
  ]);
});

test("the title is told where the words are others", () => {
  expect(leadsIn("[[Kiln notes]]")[0]?.title).toBe("The kiln");
  expect(leadsIn("[[kiln notes|THE KILN]]")[0]?.title).toBeUndefined();
});

test("a name is read as Archive reads it", () => {
  // Case, width and the ending do not matter, nor does a heading.
  expect(leadTo("[[ＫＩＬＮ notes.md#Heat]]")).toEqual([ONE]);
  // With a slash it is the whole path from the folder of Archive.
  expect(leadTo("[[Workshop/Glazes/2026]] [[/Rent]]")).toEqual([TWO, THREE]);
  expect(leadTo("[[Glazes/2026]]")).toEqual([undefined]);
  // In a table the mark before a label is escaped.
  expect(leadsIn("| [[2026\\|glazes]] |")[0]).toEqual({
    said: "[[2026|glazes]]",
    words: "glazes",
    to: TWO,
    title: "2026",
  });
});

test("a heading of the same text and a picture are no documents", () => {
  expect(leadsIn("[[#Here]] ![[photo.png]]")).toEqual([]);
});

test("a path leads from the folder the text is in", () => {
  expect(leadsIn("", filed("Glazes/2026.md#Blue", "../Rent.md"))).toEqual([
    { said: "Glazes/2026.md#Blue", words: "", to: TWO, title: "2026" },
    { said: "../Rent.md", words: "", to: THREE, title: "Rent" },
  ]);
  const of = (path: string) => leadsIn("", filed(path))[0];
  expect(of("Kiln%20notes.md")?.to).toBe(ONE);
  expect(of("../../Rent.md")?.to).toBeUndefined();
  const named = { links: [to(ONE, "Both", "a & b.md")], path: "" };
  const both = leadsIn("", { ...named, ...filed("a &amp; b.md") });
  expect(both).toMatchObject([{ said: "a & b.md", to: ONE }]);
});

test("a name Archive could not settle leads nowhere, whatever else is linked", () => {
  const found = leadsIn("[[x/Notes]] [[Notes#Heat]] [[Plans]]", {
    links: [to(ONE, "A", "x/Notes.md"), to(TWO, "B", "Plans.md")],
    // The path is another link than the name.
    unresolved: ["[[Notes]]", "Plans"],
  });
  expect(found.map((one) => one.to)).toEqual([ONE, undefined, TWO]);
});

test("what Archive did not say is linked leads nowhere", () => {
  expect(leadsIn("[[Lost plan]]")).toEqual([
    { said: "[[Lost plan]]", words: "Lost plan" },
  ]);
  expect(leadTo(`archive:${"9".repeat(32)}`)).toEqual([undefined]);
});

test("a name two documents share leads to neither", () => {
  const two = [to(ONE, "A", "x/Notes.md"), to(TWO, "B", "y/Notes.md")];
  expect(
    leadsIn("[[Notes]] [[y/Notes]]", { links: two }).map((one) => one.to),
  ).toEqual([undefined, TWO]);
});

test("a reference leads to its document, in another record as well", () => {
  const found = leadsIn(
    `From archive:${ONE}, archive:${THREE} and archive:${FOUR}.`,
  );
  expect(found.map(({ words, to }) => [words, to])).toEqual([
    ["The kiln", ONE],
    ["Rent", THREE],
    ["Plans", FOUR],
  ]);
});

test("only what has the shape of a reference is one", () => {
  for (const good of [ONE, THREE, FOUR]) {
    expect(isReference(good)).toBe(true);
    expect(addressOf(good).split("/")).toHaveLength(3);
  }
  for (const bad of [
    "",
    "notes",
    ONE.toUpperCase(),
    `${ONE}0`,
    `../${ONE}`,
    `a/b/${ONE}`,
    `/${ONE}`,
    `${ONE}?do=erase`,
    `${ONE}/..`,
    ` ${ONE}`,
    `${ONE}\n`,
  ])
    expect(isReference(bad)).toBe(false);
});

test("only a document its own text leads to is opened", () => {
  const leads = leadsIn(`archive:${ONE} [[Lost]]`);
  expect(toDocument(`archive:${ONE}`, leads)).toBe(ONE);
  expect(toDocument(`archive:${TWO}`, leads)).toBeUndefined();
  expect(toDocument(ONE, leads)).toBeUndefined();
  expect(toDocument(`archive:${ONE}#x`, leads)).toBeUndefined();
  expect(toDocument(`archive:${ONE}`, undefined)).toBeUndefined();
  expect(toDocument("https://a.example/", leads)).toBeUndefined();
});

test("code is shown as it is, and the same link is told of once", () => {
  const text = "`[[Kiln notes]]`\n\n```\n[[2026]]\n```\n[[Rent]] [[Rent]]";
  expect(leadsIn(text).map(({ said }) => said)).toEqual(["[[Rent]]"]);
});

const heads = (...levels: number[]) =>
  levels.map((level, at) => ({ level, words: `${at}`, at }));

test("the headings of the two highest levels are listed", () => {
  expect(listed(heads(2, 3, 4, 2)).map(({ at }) => at)).toEqual([0, 1, 3]);
  expect(listed(heads(1, 2, 3, 1)).map(({ at }) => at)).toEqual([0, 1, 3]);
  expect(listed(heads(3, 3, 3)).map(({ at }) => at)).toEqual([0, 1, 2]);
});

test("a heading without words is not listed, and the others keep their place", () => {
  const all = heads(2, 2, 2, 2);
  expect(
    listed(all.map((one) => (one.at === 1 ? { ...one, words: "" } : one))).map(
      ({ at }) => at,
    ),
  ).toEqual([0, 2, 3]);
});

test("a text with fewer than three headings has no list of them", () => {
  expect(listed(heads(2, 2))).toEqual([]);
  expect(listed(heads(2, 4, 4, 2))).toEqual([]);
});
