import { t } from "../../src/language.ts";
import { withoutRemarks } from "../remarks.ts";
import { isFormula } from "./figures.ts";

/** What of Markdown's HTML is kept. Everything else gives way to its words. */
const KEPT = new Set(
  "p h1 h2 h3 h4 h5 h6 ul ol li blockquote pre code em strong del sup sub br hr table thead tbody tr th td div section span a details summary".split(
    " ",
  ),
);
/** What an element says beside its words. */
const SAID = new Set(
  "class open start align colspan rowspan data-original-content data-language".split(
    " ",
  ),
);

function make(tag: string, words: string, name: string): HTMLElement {
  const node = document.createElement(tag);
  node.textContent = words;
  node.className = name;
  return node;
}

/** Where a link leads is always there to be read, whatever it is called. */
function link(from: Element) {
  const to = from.getAttribute("href") ?? "";
  for (const { name } of [...from.attributes]) from.removeAttribute(name);
  if (to.startsWith("#") && from.closest("sup, .footnotes, .footnote-backrefs"))
    return from.replaceWith(...from.childNodes);
  if ((from.textContent ?? "").trim() !== to)
    from.after(make("span", to, "address"));
  if (/^https:\/\//i.test(to)) from.setAttribute("href", to);
  else from.replaceWith(...from.childNodes);
}

function code(from: Element) {
  if (isFigure(from)) return;
  const inner = from.querySelector("code");
  const language = /language-(\S+)/.exec(inner?.className ?? "")?.[1];
  if (language) from.before(make("p", language, "language"));
}

/** What is drawn by a library of its own, once it is there. */
const isFigure = (from: Element) =>
  from.matches(".preprocessed-mermaid, .preprocessed-math");

/** The page tells of the remarks above the text, and the original has them. */
function remarks(body: HTMLElement) {
  const all = document.createTreeWalker(body, NodeFilter.SHOW_TEXT);
  const found: Text[] = [];
  while (all.nextNode())
    if (
      all.currentNode instanceof Text &&
      !all.currentNode.parentElement?.closest("pre, code")
    )
      found.push(all.currentNode);
  for (const one of found) {
    const rest = withoutRemarks(one.data);
    if (rest !== one.data) one.data = rest;
  }
  for (const one of body.querySelectorAll("p"))
    if (!one.childElementCount && !one.textContent?.trim()) one.remove();
}

/** Leaves of `body` what shows words, and nothing that acts or loads. The
 * frame it is shown in could do neither. This keeps it from looking so. */
export function clean(body: HTMLElement) {
  remarks(body);
  // What is folded away is there to be read as well.
  for (const fold of body.querySelectorAll("details")) fold.open = true;
  for (const box of body.querySelectorAll("input"))
    box.replaceWith(
      make("span", box.hasAttribute("checked") ? "☑" : "☐", "box"),
    );
  for (const picture of body.querySelectorAll("img")) {
    const what = t("Picture, not loaded: ", "画像（読み込みません）：");
    picture.replaceWith(
      make("span", what + (picture.getAttribute("alt") ?? ""), "picture"),
      make("span", picture.getAttribute("src") ?? "", "address"),
    );
  }
  for (const notes of body.querySelectorAll(".footnote-backrefs"))
    notes.remove();
  for (const from of body.querySelectorAll(".md-link")) {
    const to = from.getAttribute("data-md-link") ?? "";
    from.replaceWith(...from.childNodes, make("span", to, "address"));
  }
  for (const from of body.querySelectorAll("a")) link(from);
  // Where every line stays one, the end of this one would count twice.
  for (const { nextSibling } of body.querySelectorAll("br"))
    if (nextSibling instanceof Text)
      nextSibling.data = nextSibling.data.replace(/^\n/, "");
  for (const from of body.querySelectorAll(".preprocessed-math-inline")) {
    const tex = from.textContent ?? "";
    if (!isFormula(tex)) from.replaceWith(`$${tex}$`);
  }
  for (const from of body.querySelectorAll("pre")) code(from);
  for (const one of [...body.querySelectorAll("*")]) {
    if (!KEPT.has(one.localName)) {
      one.replaceWith(...one.childNodes);
      continue;
    }
    for (const { name } of [...one.attributes]) {
      if (!SAID.has(name) && !(one.localName === "a" && name === "href"))
        one.removeAttribute(name);
    }
  }
}

/** What the HTML shows. */
export function draw(html: string): Node[] {
  const { body } = new DOMParser().parseFromString(html, "text/html");
  clean(body);
  return [...body.childNodes].map((node) => document.importNode(node, true));
}
