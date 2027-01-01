import { createSignal } from "solid-js";

/** The pages there are. Every other address is for the server to answer. */
const OURS = [
  "",
  "accounts",
  "wait",
  "now",
  "more",
  "tasks",
  "inbox",
  "journal",
  "sent",
  "ledger",
  "rules",
  "ais",
  "settings",
];

/** An entry of the ledger is shown with the call it is about. */
function canonical() {
  const { pathname, search } = location;
  const call = new URLSearchParams(search).get("call");
  if (pathname === "/ledger" && call)
    history.replaceState(null, "", `/sent/${encodeURIComponent(call)}`);
}

const parts = () => {
  canonical();
  return location.pathname.split("/").filter(Boolean);
};
const [route, setRoute] = createSignal(parts());
const [search, setSearch] = createSignal(location.search);

function arrive() {
  setRoute(parts());
  setSearch(location.search);
}

export const page = () => route()[0] ?? "";
/** Which of the things on the page is open. */
export const one = () => route()[1];
/** What the address says by that name of what the page is to show. */
export const asked = (name: string) =>
  new URLSearchParams(search()).get(name) ?? undefined;

export function isOurs(path: string) {
  const [plain = ""] = path.split(/[?#]/);
  return OURS.includes(plain.split("/")[1] ?? "");
}

export function go(to: string) {
  if (!isOurs(to)) return location.assign(to);
  history.pushState(null, "", to);
  arrive();
}

/** Has the page show something else, while what is open stays open. */
export const show = (asks: string) => go(location.pathname + asks);

/** Turns the links between our pages into steps without a new page. */
export function follow() {
  addEventListener("popstate", arrive);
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
