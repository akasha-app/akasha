import { createSignal } from "solid-js";

/** The pages drawn here. The server draws the others, and leads to them. */
const OURS = ["now", "more"];

const parts = () => location.pathname.split("/").filter(Boolean);
const [route, setRoute] = createSignal(parts());

export const page = () => route()[0] ?? "";

export const isOurs = (path: string) =>
  OURS.includes(path.split("/")[1]?.split(/[?#]/)[0] ?? "");

export function go(to: string) {
  if (!isOurs(to)) return location.assign(to);
  history.pushState(null, "", to);
  setRoute(parts());
}

/** Turns the links between our pages into steps without a new page. */
export function follow() {
  addEventListener("popstate", () => setRoute(parts()));
  document.addEventListener("click", (event) => {
    const link = (event.target as Element).closest?.("a");
    const to = link?.getAttribute("href");
    const apart =
      event.button || event.metaKey || event.ctrlKey || event.shiftKey;
    if (!to || apart || event.altKey || event.defaultPrevented) return;
    if (!to.startsWith("/") || !isOurs(to)) return;
    event.preventDefault();
    go(to);
  });
}
