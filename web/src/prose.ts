import { t } from "./language.ts";

// The HTML that Akasha makes of Markdown is never put in the page. It is read
// in a document of its own, where nothing runs or loads, and only the elements
// below are built anew. So another's text cannot bring a button, a form, a
// picture, a style, an id or a way to another place of the Desk.

const SAME = new Set(
  "p ul ol li blockquote pre code em strong del sup sub br hr table thead tbody tr th td".split(
    " ",
  ),
);
/** The Desk's own headings stand above those of a text. */
const HEADINGS: Record<string, string> = {
  h1: "h4",
  h2: "h4",
  h3: "h5",
  h4: "h5",
  h5: "h6",
  h6: "h6",
};

function make(tag: string, words = "", name = ""): HTMLElement {
  const node = document.createElement(tag);
  if (words) node.textContent = words;
  if (name) node.className = name;
  return node;
}

function wrap(tag: string, from: Node): HTMLElement {
  const node = make(tag);
  node.append(...inside(from));
  return node;
}

const inside = (from: Node): Node[] => [...from.childNodes].flatMap(build);

/** Where a link leads is always there to be read, whatever it is called. */
function link(from: Element, to: string): Node[] {
  const isNamedSo = (from.textContent ?? "").trim() === to;
  const address = isNamedSo ? [] : [make("span", to, "address")];
  if (!/^https:\/\//i.test(to)) return [...inside(from), ...address];
  const a = document.createElement("a");
  a.append(...inside(from));
  a.href = to;
  a.target = "_blank";
  a.rel = "noopener noreferrer";
  return [a, ...address];
}

function code(from: Element): Node[] {
  const name = from.querySelector("code")?.className ?? "";
  const language =
    /language-(\S+)/.exec(name)?.[1] ??
    (from.classList.contains("preprocessed-mermaid") ? "mermaid" : "");
  const pre = make("pre", from.textContent ?? "");
  return language ? [make("p", language, "language"), pre] : [pre];
}

function build(from: Node): Node[] {
  if (from.nodeType === Node.TEXT_NODE)
    return [document.createTextNode(from.textContent ?? "")];
  if (!(from instanceof Element)) return [];
  if (from.classList.contains("footnote-backrefs")) return [];
  const tag = from.localName;
  if (tag === "a") {
    const to = from.getAttribute("href") ?? "";
    const isNote =
      from.parentElement?.localName === "sup" && to.startsWith("#fn-");
    return isNote ? inside(from) : link(from, to);
  }
  if (from.classList.contains("md-link"))
    return link(from, from.getAttribute("data-md-link") ?? "");
  if (tag === "img") {
    const what = t("Picture, not loaded: ", "画像（読み込みません）：");
    return [
      make("span", what + (from.getAttribute("alt") ?? ""), "picture"),
      make("span", from.getAttribute("src") ?? "", "address"),
    ];
  }
  if (tag === "input")
    return [make("span", from.hasAttribute("checked") ? "☑" : "☐", "box")];
  if (tag === "pre") return code(from);
  const name = SAME.has(tag) ? tag : HEADINGS[tag];
  if (!name)
    return from.matches("div, section, details")
      ? [wrap("div", from)]
      : inside(from);
  const node = wrap(name, from);
  const align = from.getAttribute("align");
  if (align === "right" || align === "center") node.className = align;
  const start = from.getAttribute("start");
  if (name === "ol" && start) node.setAttribute("start", start);
  return [node];
}

/** Cells and blocks that touch are still words of their own. */
const pieces = (from: Node): string[] =>
  from.nodeType === Node.TEXT_NODE
    ? [from.textContent ?? ""]
    : [...from.childNodes].flatMap(pieces);

const words = (text: string) => text.match(/[\p{L}\p{N}]+/gu) ?? [];

/** Whether every word of the text can still be read once it is drawn. */
export function isWhole(source: string, drawn: string): boolean {
  const left = new Map<string, number>();
  for (const one of words(drawn)) left.set(one, (left.get(one) ?? 0) + 1);
  // The marks of a list and of a footnote are drawn by other means.
  const plain = source
    .replace(/^\[\^\d{1,3}\]:/gm, "")
    .replace(/^(\s*)(?:[-*+]|\d{1,3}[.)])\s+(?:\[[ xX]\]\s)?/gm, "$1");
  return words(plain).every((one) => {
    const many = left.get(one) ?? 0;
    left.set(one, many - 1);
    return many > 0;
  });
}

/** Nothing where drawing the text would hide any of its words. */
export function draw(source: string, html: string): HTMLElement | undefined {
  const { body } = new DOMParser().parseFromString(html, "text/html");
  const root = make("div", "", "prose");
  for (const from of body.childNodes) {
    if (from.nodeType !== Node.TEXT_NODE) root.append(...build(from));
    // Markup written into the text stands between the paragraphs, as typed.
    else if (from.textContent?.trim())
      root.append(make("p", from.textContent.trim(), "typed"));
  }
  return isWhole(source, pieces(root).join(" ")) ? root : undefined;
}
