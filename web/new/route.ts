import { createSignal } from "solid-js";
import { isOurs, isReport, movedTo } from "./address.ts";

const parts = () => {
  const moved = movedTo(location.pathname, location.search);
  if (moved) history.replaceState(null, "", moved);
  return location.pathname.split("/").filter(Boolean);
};
const [route, setRoute] = createSignal(parts());
const [search, setSearch] = createSignal(location.search);

/** How far down each place was read. The report is come back to again and again,
 * and is then open where the person left it. */
const reached = new Map<string, number>();
let here = location.pathname;
const placeOf = (path: string) => (isReport(path) ? "/" : path);

/** So long what is read of a page may still come and make it longer. */
const COMES = 5000;
const ACTS = ["wheel", "touchstart", "pointerdown", "keydown"] as const;
let rest = () => {};

/** Goes down as far as one had read, once the page reaches that far. Whoever
 * does something meanwhile is left where they are. */
function readOn(top: number) {
  rest();
  const sizes = new ResizeObserver(() => {
    scrollTo({ top, behavior: "instant" });
    // A frame can make the page shorter once more before it has drawn.
    if (!top) rest();
  });
  const late = setTimeout(() => rest(), COMES);
  rest = () => {
    sizes.disconnect();
    clearTimeout(late);
    for (const act of ACTS) removeEventListener(act, rest);
    rest = () => {};
  };
  for (const act of ACTS) addEventListener(act, rest, { passive: true });
  sizes.observe(document.body);
}

function arrive(isBack = false) {
  setRoute(parts());
  setSearch(location.search);
  const [from, to] = [here, location.pathname];
  here = to;
  if (from === to) return;
  reached.set(placeOf(from), scrollY);
  const isKept = isBack || to === "/";
  const top = (isKept && reached.get(placeOf(to))) || 0;
  readOn(top);
}

export const page = () => route()[0] ?? "";
/** Which of the things on the page is open. */
export const one = () => route()[1];
/** Whether the report of today is what is shown. */
export const isToday = () => page() === "" || page() === "wait";
/** Whether it is a report or a day that was. */
export const isWritten = () => ["day", "report"].includes(page());
/** What the address says by that name of what the page is to show. */
export const asked = (name: string) =>
  new URLSearchParams(search()).get(name) ?? undefined;

export function go(to: string) {
  if (!isOurs(to)) return location.assign(to);
  history.pushState(null, "", to);
  arrive();
}

/** Has the page show something else of what it shows. */
export const show = (asks: string) => go(location.pathname + asks);

/** The same as `go`, where the address that led here is of no use any more. */
export function goInstead(to: string) {
  history.replaceState(null, "", to);
  arrive();
}

/** Turns the links between our pages into steps without a new page. */
export function follow() {
  history.scrollRestoration = "manual";
  addEventListener("popstate", () => arrive(true));
  document.addEventListener("click", (event) => {
    const link = (event.target as Element).closest?.("a");
    const to = link?.getAttribute("href");
    const apart =
      event.button || event.metaKey || event.ctrlKey || event.shiftKey;
    if (!to || link?.target || apart || event.altKey || event.defaultPrevented)
      return;
    if (!/^\/(?!\/)/.test(to) || !isOurs(to)) return;
    event.preventDefault();
    go(to);
  });
}
