import { t } from "../../src/language.ts";
import { beyond } from "./beyond.ts";
import { say } from "./outside.ts";

// What is wider than the sheet it stands on: where it goes on, and a figure on
// a sheet of its own.

const WIDE = ".figure, table, pre";

function tell(box: Element) {
  const sides = beyond(box);
  if (sides) box.setAttribute("data-beyond", sides);
  else box.removeAttribute("data-beyond");
}

/** The figures that are drawn, which a page names by their number. */
const drawingsOf = (place: Element) => [
  ...place.querySelectorAll<HTMLElement>(".figure:has(> svg)"),
];

/** Marks each box that goes on, and lets the keys move it. */
export function markWide(place: Element) {
  for (const box of place.querySelectorAll(WIDE)) {
    tell(box);
    const isMoved =
      box.hasAttribute("data-beyond") ||
      (box.matches(".source") && box.scrollHeight > box.clientHeight);
    if (isMoved) box.setAttribute("tabindex", "0");
    else box.removeAttribute("tabindex");
  }
  if (document.body.classList.contains("large")) return;
  for (const [number, figure] of drawingsOf(place).entries()) {
    const next = figure.nextElementSibling;
    const button = next?.matches(".larger") ? next : undefined;
    if (!figure.hasAttribute("data-beyond")) button?.remove();
    else if (!button) {
      const larger = document.createElement("button");
      larger.type = "button";
      larger.className = "larger";
      larger.textContent = t("See all of it", "図の全体を見る");
      larger.addEventListener("click", () =>
        say({ says: "enlarge", figure: number }),
      );
      figure.after(larger);
    }
  }
}

export function followWide(place: Element) {
  // It does not bubble.
  place.addEventListener("scroll", (event) => tell(event.target as Element), {
    capture: true,
    passive: true,
  });
}

/** Leaves one figure alone in the frame, all of it at first. Pressed, its
 * words are as large as they were drawn. */
export function showLarge(place: Element, number: number) {
  const figure = drawingsOf(place)[number];
  const drawing = figure?.querySelector("svg");
  if (!figure || !drawing) return place.replaceChildren();
  const width = Number(drawing.getAttribute("width")) || 1;
  const height = Number(drawing.getAttribute("height")) || 1;
  const turn = document.createElement("button");
  turn.type = "button";
  turn.className = "larger";
  place.replaceChildren(figure, turn);
  let isWhole = true;
  const LARGE = 1.15;
  const fit = () => {
    const whole = Math.min(
      figure.clientWidth / width,
      figure.clientHeight / height,
      1.5,
    );
    const scale = isWhole ? whole : LARGE;
    drawing.style.minWidth = "0";
    drawing.style.maxWidth = "none";
    drawing.style.width = `${Math.floor(width * scale)}px`;
    drawing.style.height = `${Math.floor(height * scale)}px`;
    turn.hidden = isWhole && whole >= 0.9;
    turn.textContent = isWhole
      ? t("Make the words larger", "文字を大きくする")
      : t("See all of it", "図の全体を見る");
    markWide(place);
    // As much as it takes at the larger of the two, and the button below it.
    say({ says: "height", height: Math.ceil(height * LARGE) + 64 });
  };
  /** Keeps the place that was pressed below the finger. */
  const change = (x = 0, y = 0) => {
    if (turn.hidden) return;
    const before = drawing.getBoundingClientRect();
    isWhole = !isWhole;
    fit();
    const after = drawing.getBoundingClientRect();
    figure.scrollLeft += ((x - before.left) / before.width) * after.width - x;
    figure.scrollTop += ((y - before.top) / before.height) * after.height - y;
    tell(figure);
  };
  turn.addEventListener("click", () => change());
  figure.addEventListener("click", ({ clientX, clientY }) =>
    change(clientX, clientY),
  );
  new ResizeObserver(fit).observe(figure);
  // The page cannot hear a key that is pressed in here.
  document.addEventListener("keydown", ({ key }) => {
    if (key === "Escape") say({ says: "close" });
  });
  fit();
}
