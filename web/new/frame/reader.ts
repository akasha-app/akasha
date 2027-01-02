import "@arto-app/markdown/bundles/embed.css";
import "./reader.css";
import { t } from "../../src/language.ts";
import { type Look, wear } from "../../src/look.ts";
import { type Draws, drawDiagram, drawFormula, type Sets } from "./figures.ts";
import { begin, listen, onShade, say, shade } from "./outside.ts";
import type { ReaderSeeks, ReaderShows } from "./protocol.ts";
import { draw } from "./text.ts";
import { followWide, markWide, showLarge } from "./wide.ts";

/** What arto.js, which stands before this in the page, gives. */
interface Arto {
  render: (viewer: Element) => void;
  setTheme: (theme: string) => Promise<void>;
  provideMermaid: (library: Draws) => void;
  provideKatex: (library: Sets) => void;
}

const arto = (window as { ArtoRenderer?: unknown }).ArtoRenderer as
  | Arto
  | undefined;

const place = document.getElementById("text") as HTMLElement;
let look: Look = "";
let shown = "";
let source = "";
let drawing = Promise.resolve();

function make(tag: string, words: string, name = ""): HTMLElement {
  const node = document.createElement(tag);
  node.textContent = words;
  node.className = name;
  return node;
}

// Kept from Arto itself, which would draw with what the text asks for.
let drawer: Draws | undefined;
let setter: Sets | undefined;
if (arto) {
  arto.provideMermaid = (library) => {
    drawer = library;
  };
  arto.provideKatex = (library) => {
    setter = library;
  };
}

const coming = new Map<string, Promise<void>>();
/** What draws figures is large, and few texts have one. */
function library(name: "mermaid" | "math") {
  const known = coming.get(name);
  if (known) return known;
  const loading = new Promise<void>((done) => {
    const script = document.createElement("script");
    script.src = `/frame/${name}.js`;
    script.onload = () => done();
    // The source of each figure then stays in its place.
    script.onerror = () => done();
    document.head.append(script);
  });
  coming.set(name, loading);
  return loading;
}

/** Browsers stop the observer of a frame that is out of sight, so a text far
 * down a page is measured once it is drawn as well. */
function measure() {
  markWide(place);
  // Whoever answers has not seen what lies beyond the edge.
  const { body } = document;
  if (body.classList.contains("goes-out") && !place.querySelector(".original"))
    for (const box of place.querySelectorAll(".figure, table, pre"))
      if (box.scrollWidth > box.clientWidth + 1) {
        addOriginal(source);
        break;
      }
  say({
    says: "height",
    height: Math.ceil(place.getBoundingClientRect().height),
  });
}

/** How long a text may take to draw all its figures, one after another. */
const LONGEST = 1_500;
/** How far a wide diagram is made smaller before it has to be moved. */
const SMALLEST = 0.9;

const figure = (markup: string) => {
  const box = make("div", "", "figure");
  box.setAttribute("role", "group");
  box.setAttribute("aria-label", t("Figure", "図"));
  box.innerHTML = markup;
  const drawing = box.querySelector("svg");
  const width = Number(drawing?.getAttribute("width"));
  if (drawing && width)
    drawing.style.minWidth = `${Math.round(width * SMALLEST)}px`;
  return box;
};

function asSource(from: Element) {
  const plain = make("pre", "", "source");
  plain.append(make("code", from.textContent ?? ""));
  from.replaceWith(
    plain,
    make(
      "p",
      t(
        "This cannot be drawn, so it stands as it was written.",
        "図にできないので、書かれたまま出しています。",
      ),
      "undrawn",
    ),
  );
}

/** Puts the figures in the places of their sources. Says whether one of them
 * lacks a word that was left to be drawn. The page tells of the others. */
function drawFigures(text: HTMLElement, goesOut: boolean): boolean {
  const before = performance.now();
  const isLate = () => performance.now() - before > LONGEST;
  let misses = false;
  let number = 0;
  for (const from of text.querySelectorAll(".preprocessed-mermaid")) {
    const { fontFamily } = getComputedStyle(text);
    const options = {
      fontFamily,
      fontSize: 14,
      idPrefix: `figure-${number++}`,
      // It is shown the way round its author wrote it.
      autoDirection: false,
    };
    const drawn =
      drawer && !isLate()
        ? drawDiagram(drawer, from.textContent ?? "", options, goesOut)
        : undefined;
    if (!drawn) {
      asSource(from);
      continue;
    }
    const box = figure(drawn.svg);
    from.replaceWith(box);
    if (!drawn.misses) continue;
    misses = true;
    box.after(
      make(
        "p",
        t(
          "The original says more than this figure.",
          "この図には出ていない言葉が、原文にあります。",
        ),
        "undrawn",
      ),
    );
  }
  for (const from of text.querySelectorAll(
    ".preprocessed-math-inline, .preprocessed-math-display, .preprocessed-math",
  )) {
    const isBlock = !from.matches(".preprocessed-math-inline");
    const tex = from.textContent ?? "";
    const set =
      setter && !isLate() ? drawFormula(setter, tex, isBlock) : undefined;
    if (!set) {
      if (isBlock) asSource(from);
      else from.replaceWith(make("code", `$${tex}$`));
    } else if (isBlock) from.replaceWith(figure(set));
    else from.innerHTML = set;
  }
  return misses;
}

/** What is about to go out is there whole where a figure of it says less, or
 * is not all in sight. */
function addOriginal(source: string) {
  place.append(
    make(
      "p",
      t(
        "Not all of the figures is in sight. As it was written:",
        "図や表に見えていない部分があるので、原文も出しています。",
      ),
      "hides",
    ),
    make("pre", source, "original"),
  );
}

async function show(told: ReaderShows, key: string) {
  const text = document.createElement("div");
  text.className = "markdown-body";
  text.append(...draw(told.html, told.leads));
  if (!text.textContent?.trim())
    text.append(
      make(
        "p",
        t("Nothing of it is shown.", "表示されるものはありません。"),
        "undrawn",
      ),
    );
  place.replaceChildren(text);
  measure();
  await Promise.all([
    text.querySelector(".preprocessed-mermaid") && library("mermaid"),
    text.querySelector("[class^='preprocessed-math']") && library("math"),
  ]);
  if (key !== shown) return;
  const misses = drawFigures(text, !!told.goesOut);
  if (misses && told.goesOut && !place.querySelector(".original"))
    addOriginal(told.text);
  // Arto would put a button of its own into each of them.
  for (const pre of place.querySelectorAll("pre"))
    pre.dataset.copyButtonAdded = "none";
  arto?.render(place);
  if (told.only !== undefined) return showLarge(place, told.only);
  measure();
}

/** Goes to a heading, once the figures above it have their height. */
async function seek({ heading, asked, until }: ReaderSeeks) {
  await drawing;
  // By now the focus is the person's again.
  if (Date.now() > until) return;
  const one = place.querySelectorAll<HTMLElement>("h1, h2, h3, h4, h5, h6")[
    heading
  ];
  if (!one) return;
  // Whoever reads by the keyboard or by ear goes on from there.
  one.tabIndex = -1;
  one.focus({ preventScroll: true });
  const top = Math.round(one.getBoundingClientRect().top + scrollY);
  say({ says: "heading", asked, top });
}

const paint = () => {
  wear(look);
  void arto?.setTheme(shade(look));
};

document.addEventListener("click", (event) => {
  const link = (event.target as Element).closest?.("a");
  if (!link) return;
  event.preventDefault();
  say({ says: "open", to: link.href });
});

new ResizeObserver(measure).observe(place);
followWide(place);

begin();
onShade(paint);
listen<ReaderShows | ReaderSeeks>((told) => {
  if (told.show === "heading") return void seek(told);
  look = told.look;
  document.body.classList.toggle("lead", !!told.isLead);
  document.body.classList.toggle("own", !!told.isOwn);
  document.body.classList.toggle("goes-out", !!told.goesOut);
  document.body.classList.toggle("large", told.only !== undefined);
  document.body.classList.toggle("keeps-lines", !!told.keepsLines);
  paint();
  const key = `${told.text}\n${told.html}\n${JSON.stringify(told.leads)}`;
  if (key === shown) return;
  shown = key;
  source = told.text;
  drawing = show(told, key);
});
